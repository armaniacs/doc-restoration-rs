PYTHON_VERSION ?= 3.12
RESEARCH_DIR := $(CURDIR)/research/doc-restoration
UV_RUN := uv run --no-project --python $(PYTHON_VERSION) --with pillow --with numpy

.PHONY: ci test test-full test-train docs-charset icon build-rust app run-gui check-rust test-rust e2e-gui package-check release-check release clean

# Python research tests and CP932 docs charset check.
# Tests that need the font file or the training extras are skipped; they never trigger a download.
ci: test docs-charset

icon:
	python3 $(CURDIR)/scripts/generate-icon.py

build-rust:
	cargo build

app:
	./scripts/build-macos-app.sh

run-gui:
	cargo run -p doc-restoration-gui

check-rust:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	node --check gui/dist/app.js
	node --check site/demo.js
	python3 scripts/check-site.py
	bash -n scripts/build-macos-app.sh scripts/e2e-gui.sh scripts/release.sh

test-rust:
	cargo test --workspace
	cargo test --doc

e2e-gui:
	./scripts/e2e-gui.sh

package-check:
	@tmp=$$(mktemp); trap 'rm -f "$$tmp"' EXIT; \
	RUSTC_WRAPPER="" cargo package -p doc-restoration --list --locked > "$$tmp"; \
	cat "$$tmp"; \
	! grep -E '\.(onnx|pt|pth|safetensors)$$|eval-local/|private/|research/' "$$tmp"; \
	grep -qx 'LICENSE-MIT' "$$tmp"; \
	grep -qx 'LICENSE-APACHE' "$$tmp"; \
	grep -qx 'NOTICE' "$$tmp"; \
	grep -qx 'manifest.json' "$$tmp"; \
	RUSTC_WRAPPER="" cargo package -p doc-restoration --locked

release-check:
	ASSETS_DIR="$(ASSETS_DIR)" RELEASE_NOTES="$(RELEASE_NOTES)" \
	SKIP_GH="$(SKIP_GH)" SKIP_CRATES="$(SKIP_CRATES)" \
	ALLOW_BRANCH="$(ALLOW_BRANCH)" ALLOW_DIRTY="$(ALLOW_DIRTY)" \
	./scripts/release.sh --dry-run

release:
	ASSETS_DIR="$(ASSETS_DIR)" RELEASE_NOTES="$(RELEASE_NOTES)" \
	SKIP_GH="$(SKIP_GH)" SKIP_CRATES="$(SKIP_CRATES)" \
	ALLOW_BRANCH="$(ALLOW_BRANCH)" \
	./scripts/release.sh

test:
	$(UV_RUN) python -W error -I -m unittest discover -s $(RESEARCH_DIR)/tests -t $(RESEARCH_DIR)

# Runs every test that needs only the font; DOCRES_FONTS_DIR must point at the output of `docres fetch-fonts`.
test-full:
	@test -n "$(DOCRES_FONTS_DIR)" || { echo "set DOCRES_FONTS_DIR"; exit 2; }
	DOCRES_FONTS_DIR=$(DOCRES_FONTS_DIR) $(MAKE) test

# Runs the whole suite including training and the tract round trip. TRAIN_PYTHON is an
# interpreter with research/doc-restoration/requirements-train.txt installed;
# DOCRES_TRACT_HARNESS is the binary built from research/doc-restoration/tract-harness.
test-train:
	@test -n "$(TRAIN_PYTHON)" -a -n "$(DOCRES_FONTS_DIR)" || { echo "set TRAIN_PYTHON and DOCRES_FONTS_DIR"; exit 2; }
	DOCRES_FONTS_DIR=$(DOCRES_FONTS_DIR) DOCRES_TRACT_HARNESS=$(DOCRES_TRACT_HARNESS) \
		$(TRAIN_PYTHON) -W error::DeprecationWarning -I -m unittest discover -s $(RESEARCH_DIR)/tests -t $(RESEARCH_DIR)

docs-charset:
	python3 $(CURDIR)/scripts/check-docs-charset.py

clean:
	cargo clean
	rm -rf $(CURDIR)/target $(CURDIR)/dist $(CURDIR)/gui/src-tauri/gen $(RESEARCH_DIR)/target $(RESEARCH_DIR)/tract-harness/target
	find $(RESEARCH_DIR) $(CURDIR)/scripts -type d -name __pycache__ -prune -exec rm -rf {} +
	find $(RESEARCH_DIR) $(CURDIR)/scripts -type f -name '*.pyc' -delete
