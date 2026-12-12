CARGO ?= cargo
PACKAGE := ldlt-gpu-device
TARGET ?= wasm32-unknown-unknown

# Pre-publication bootstrap. ldlt-gpu-protocol and ldlt-gles are not on
# crates.io yet, so packaging and publish verification resolve them from a
# local registry built from the sibling checkouts (see README). Once both
# 0.1.0 releases are public, run the cargo commands without REGISTRY_CONFIG.
LOCAL_REGISTRY ?= $(HOME)/tmp-ldlt-registry
REGISTRY_CONFIG = --config 'source.crates-io.replace-with="ldlt-local"' \
	--config 'source.ldlt-local.local-registry="$(LOCAL_REGISTRY)"'

.PHONY: all fmt check clippy test test-release wasm doc package verify dry-run ci clean

all: ci

fmt:
	$(CARGO) fmt --check

clippy:
	$(CARGO) clippy --all-targets -- -D warnings

test:
	$(CARGO) test

test-release:
	$(CARGO) test --release

wasm:
	$(CARGO) build --target $(TARGET)

doc:
	RUSTDOCFLAGS='-D warnings' $(CARGO) doc --no-deps

package:
	$(CARGO) $(REGISTRY_CONFIG) package --list
	$(CARGO) $(REGISTRY_CONFIG) package

verify: package
	rm -rf target/package-verify
	mkdir -p target/package-verify
	tar -xzf target/package/$(PACKAGE)-*.crate -C target/package-verify
	$(CARGO) $(REGISTRY_CONFIG) test \
		--manifest-path target/package-verify/$(PACKAGE)-*/Cargo.toml

# Verified dry-run: packaging and the unpacked tarball build both resolve the
# unpublished dependencies from LOCAL_REGISTRY. `--registry crates-io` keeps
# the publish target on crates.io while the local source replacement provides
# the dependency crates.
dry-run:
	$(CARGO) $(REGISTRY_CONFIG) publish --dry-run --registry crates-io

ci: fmt clippy test test-release wasm doc package dry-run

clean:
	$(CARGO) clean
