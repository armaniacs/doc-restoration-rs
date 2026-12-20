PYTHON_VERSION ?= 3.12
RESEARCH_DIR := $(CURDIR)/research/doc-restoration
UV_RUN := uv run --no-project --python $(PYTHON_VERSION) --with pillow --with numpy

.PHONY: ci test test-full docs-charset

# No Cargo workspace exists yet, so ci covers the research tools and the docs.
# Tests that need the font file are skipped; they never trigger a download.
ci: test docs-charset

test:
	$(UV_RUN) python -W error -I -m unittest discover -s $(RESEARCH_DIR)/tests -t $(RESEARCH_DIR)

# Runs every test; DOCRES_FONTS_DIR must point at the output of `docres fetch-fonts`.
test-full:
	@test -n "$(DOCRES_FONTS_DIR)" || { echo "set DOCRES_FONTS_DIR"; exit 2; }
	DOCRES_FONTS_DIR=$(DOCRES_FONTS_DIR) $(MAKE) test

docs-charset:
	python3 $(CURDIR)/scripts/check-docs-charset.py
