CARGO ?= cargo
PACKAGE := ldlt-gles
TARGET ?= wasm32-unknown-unknown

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
	$(CARGO) package

verify: package
	rm -rf target/package-verify
	mkdir -p target/package-verify
	tar -xzf target/package/$(PACKAGE)-*.crate -C target/package-verify
	$(CARGO) test --manifest-path target/package-verify/$(PACKAGE)-*/Cargo.toml

dry-run:
	$(CARGO) publish --dry-run

ci: fmt clippy test test-release wasm doc package dry-run

clean:
	$(CARGO) clean
