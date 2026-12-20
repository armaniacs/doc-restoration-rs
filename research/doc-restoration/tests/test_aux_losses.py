import importlib.util
import unittest

HAS_TORCH = importlib.util.find_spec("torch") is not None
needs_torch = unittest.skipUnless(HAS_TORCH, "training extras (torch) are not installed")

CFG = {"ink_weight": 4.0, "ssim_weight": 0.2}


def page_with_bar(thick):
    import torch
    x = torch.ones(1, 3, 32, 32)
    x[:, :, 14:14 + thick, 4:28] = 0.0
    return x


@needs_torch
class AuxLossTest(unittest.TestCase):
    def test_stroke_loss_is_zero_for_identical_and_positive_when_stroke_vanishes(self):
        from docres.train import stroke_loss
        bar = page_with_bar(3)
        self.assertAlmostEqual(float(stroke_loss(bar, bar)), 0.0, places=4)
        self.assertGreater(float(stroke_loss(page_with_bar(3) * 0 + 1.0, bar)), 0.5)

    def test_stroke_loss_penalises_broken_stroke(self):
        from docres.train import stroke_loss
        bar, broken = page_with_bar(3), page_with_bar(3).clone()
        broken[:, :, :, 14:18] = 1.0
        self.assertGreater(float(stroke_loss(broken, bar)), float(stroke_loss(bar, bar)) + 0.01)

    def test_gradient_loss_zero_for_identical_and_positive_for_blur(self):
        import torch
        import torch.nn.functional as F
        from docres.train import gradient_loss
        bar, w = page_with_bar(3), torch.ones(1, 1, 32, 32)
        blurred = F.avg_pool2d(bar, 5, 1, 2)
        self.assertEqual(float(gradient_loss(bar, bar, w)), 0.0)
        self.assertGreater(float(gradient_loss(blurred, bar, w)), 0.0)

    def test_loss_fn_adds_terms_only_when_weighted(self):
        import torch
        from docres.train import loss_fn
        pred, target, ink = page_with_bar(2), page_with_bar(3), torch.zeros(1, 32, 32)
        _, off = loss_fn(pred, target, ink, CFG)
        self.assertEqual(set(off), {"l1", "ssim"})
        total_on, on = loss_fn(pred, target, ink, {**CFG, "grad_weight": 0.5, "stroke_weight": 0.5})
        self.assertTrue({"grad", "stroke"} <= set(on))
        self.assertGreater(float(total_on), float(loss_fn(pred, target, ink, CFG)[0]))

    def test_gradients_reach_prediction(self):
        import torch
        from docres.train import loss_fn
        pred = page_with_bar(2).clone().requires_grad_(True)
        total, _ = loss_fn(pred, page_with_bar(3), torch.zeros(1, 32, 32), {**CFG, "grad_weight": 1.0, "stroke_weight": 1.0})
        total.backward()
        self.assertGreater(float(pred.grad.abs().sum()), 0.0)


if __name__ == "__main__":
    unittest.main()
