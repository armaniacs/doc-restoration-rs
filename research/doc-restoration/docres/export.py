"""ONNX export and audit. Requires the training extras (torch, onnx)."""

from __future__ import annotations

import json
from pathlib import Path

import onnx
import torch

from .fonts import sha256_file
from .model import ModelConfig, RestorationNet, count_parameters

OPSET = 17
MODEL_LICENSE = "MIT OR Apache-2.0"


class ExportError(RuntimeError):
    pass


def load_checkpoint(path: Path) -> tuple[RestorationNet, dict]:
    state = torch.load(path, map_location="cpu", weights_only=True)
    cfg = ModelConfig.from_json(state["model_config"])
    model = RestorationNet(cfg)
    model.load_state_dict(state["model"])
    return model.eval(), state


def audit_onnx(path: Path) -> dict:
    model = onnx.load(str(path))
    onnx.checker.check_model(model)

    def shape(value):
        return [d.dim_value if d.HasField("dim_value") else None for d in value.type.tensor_type.shape.dim]

    inputs, outputs = list(model.graph.input), list(model.graph.output)
    if len(inputs) != 1 or len(outputs) != 1:
        raise ExportError("expected exactly one input and one output")
    in_shape, out_shape = shape(inputs[0]), shape(outputs[0])
    if None in in_shape or None in out_shape:
        raise ExportError(f"dynamic shapes are not allowed: {in_shape} -> {out_shape}")
    opsets = {o.domain or "ai.onnx": o.version for o in model.opset_import}
    return {
        "opset": opsets.get("ai.onnx"),
        "input": {"name": inputs[0].name, "shape": in_shape},
        "output": {"name": outputs[0].name, "shape": out_shape},
        "operators": sorted({n.op_type for n in model.graph.node}),
        "node_count": len(model.graph.node),
        "sha256": sha256_file(path),
    }


def main(argv: list[str] | None = None) -> int:
    import argparse
    p = argparse.ArgumentParser(prog="docres.export")
    p.add_argument("--checkpoint", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--tile", type=int, default=256)
    args = p.parse_args(argv)
    try:
        model, state = load_checkpoint(args.checkpoint)
        info = export_onnx(model, args.out, args.tile,
                           {"step": state["step"], "model_config": state["model_config"]})
    except (ExportError, OSError, RuntimeError, ValueError, KeyError) as exc:
        print(f"error: {exc}")
        return 2
    print(json.dumps({k: info[k] for k in ("sha256", "opset", "operators", "parameters", "tile")}, sort_keys=True))
    return 0


def export_onnx(model: torch.nn.Module, out_path: Path, tile: int, checkpoint_meta: dict | None = None) -> dict:
    if tile % 4:
        raise ExportError("tile must be a multiple of 4 (two stride-2 stages)")
    scale = int(getattr(model, "scale", 1))
    aux_mask_head = bool(getattr(model, "aux_mask_head", False))
    out_path.parent.mkdir(parents=True, exist_ok=True)
    model.eval()
    dummy = torch.zeros(1, 3, tile, tile)
    with torch.no_grad():
        program = torch.onnx.export(model, dummy, dynamo=True, opset_version=OPSET,
                                    input_names=["input"], output_names=["output"])
        program.save(str(out_path))
    info = audit_onnx(out_path)
    expected_out = [1, 3, tile * scale, tile * scale]
    if info["input"]["shape"] != [1, 3, tile, tile] or info["output"]["shape"] != expected_out:
        raise ExportError(f"unexpected exported shapes: {info['input']['shape']} -> {info['output']['shape']}")
    info.update({
        "tile": tile,
        "scale": scale,
        "aux_mask_head": aux_mask_head,
        "parameters": count_parameters(model),
        "license": MODEL_LICENSE,
        "checkpoint": checkpoint_meta or {},
    })
    (out_path.with_suffix(".audit.json")).write_text(
        json.dumps(info, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return info


if __name__ == "__main__":
    raise SystemExit(main())
