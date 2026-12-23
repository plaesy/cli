.PHONY: help build release test test-one lint fmt fmt-check bench eval lme docs clean model verify reload web-bundle-dev audit package check-artifacts web-bundle web-css

help:
	@echo "Plaesy CLI - build targets"
	@echo ""
	@echo "  make build                 Debug build"
	@echo "  make release               Optimised build"
	@echo "  make reload                Build CLI and replace ~/.local/bin/plaesy with this checkout"
	@echo "  make test                  Run all tests"
	@echo "  make test-one TEST=name    Run tests matching name"
	@echo "  make eval                  Relevance evaluation (Recall@3 / MRR), prints the table"
	@echo "  make lme DATA=file.json    LongMemEval-S retrieval benchmark (STRIDE=5 for every 5th question)"
	@echo "  make bench                 Criterion benchmarks"
	@echo "  make lint                  clippy with -D warnings"
	@echo "  make fmt / fmt-check       Format / check formatting"
	@echo "  make model                 Download the ONNX embedding model (one-time)"
	@echo "  make verify                build + test + lint + fmt-check"
	@echo "  make audit                 Known-vulnerability scan (needs: cargo install cargo-audit)"
	@echo "  make package               Release binary + SHA256SUMS in dist/ (manual replacement for CI)"
	@echo "  make check-artifacts       List machine-local .plaesy files tracked by git (read-only)"

build:
	cargo build --workspace --locked

release:
	cargo build --release

test:
	cargo test --workspace --locked

test-one:
	cargo test --workspace --locked $(TEST)

eval:
	cargo test -p plaesy --test relevance_eval --locked -- --nocapture

bench:
	cargo bench --locked

STRIDE ?= 1
lme:
	@test -n "$(DATA)" || { echo "usage: make lme DATA=longmemeval_s_cleaned.json [STRIDE=5]"; exit 2; }
	cargo run --release --locked --example longmemeval -- "$(DATA)" --stride $(STRIDE)

lint:
	cargo clippy --workspace --all-targets --locked -- -D warnings

fmt:
	cargo fmt

fmt-check:
	cargo fmt -- --check

audit:
	cargo audit

# Local packaging of the release binary, equivalent to the old CI bundle step.
# Unix-style recipe; on Windows run it from Git Bash or WSL.
PACKAGE_PLATFORM ?= $(shell uname -s 2>/dev/null | tr '[:upper:]' '[:lower:]')-$(shell uname -m 2>/dev/null)
package: release web-bundle
	@rm -rf dist/package && mkdir -p dist/package
	cp target/release/plaesy dist/package/
	cp -r target/dx/plaesy-web/release/web/public dist/package/web
	cp LICENSE dist/package/
	tar -czf dist/plaesy-$(PACKAGE_PLATFORM).tar.gz -C dist/package plaesy web LICENSE
	cd dist && sha256sum plaesy-$(PACKAGE_PLATFORM).tar.gz > SHA256SUMS
	@echo "Packaged dist/plaesy-$(PACKAGE_PLATFORM).tar.gz"

# Web client bundle, built by the maintainer with the Dioxus CLI (`dx`). End users do not need dx:
# the bundle ships in the archive next to the binary as web/.
# Tailwind stylesheet from the shadcn theme and the classes the client uses (scripts/build-web-css.py).
web-css:
	python3 scripts/build-web-css.py

web-bundle: web-css
	dx build --release --platform web --package plaesy-interface-client --bin plaesy-web --features web

# Read-only: lists .plaesy paths that are machine-local state and should not be tracked.
check-artifacts:
	@git ls-files .plaesy/presence .plaesy/receipts .plaesy/analysis | sed 's/^/tracked: /' || true
	@echo "Untrack with: git rm -r --cached .plaesy/presence .plaesy/receipts .plaesy/analysis"

# Cargo.lock is intentionally kept (this crate ships binaries).
clean:
	cargo clean

docs:
	cargo doc --no-deps --open

model:
	./scripts/install-model.sh

verify: build test lint fmt-check
	@echo "All checks passed"


ifeq ($(OS),Windows_NT)
CARGO_HOME ?= $(USERPROFILE)/.cargo
CARGO ?= "$(CARGO_HOME)/bin/cargo.exe"
else
CARGO ?= cargo
endif

reload: web-bundle-dev
	$(CARGO) build --locked --bin plaesy
	$(CARGO) run --locked --bin plaesy -- install

# Bundle web debug yang disalin ke target/debug/web, tempat `plaesy install` mencarinya. Tanpa ini
# `reload` memasang binary baru tetapi UI web lama.
web-bundle-dev:
	dx build --platform web --package plaesy-interface-client --bin plaesy-web --features web
	rm -rf target/debug/web
	cp -r target/dx/plaesy-web/debug/web/public target/debug/web

.DEFAULT_GOAL := help
