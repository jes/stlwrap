all: stlwrap

WEB_DIR=web
WASM_DIR=$(WEB_DIR)/wasm
WASM_TARGET=wasm32-unknown-unknown
# Use standard Cargo install location when wasm-bindgen is not on PATH (common with mise/asdf/etc.)
WASM_BINDGEN ?= $(HOME)/.cargo/bin/wasm-bindgen

stlwrap: src/*.rs
	cargo build --release && cp target/release/stlwrap .

wasm:
	@WBG=$$(command -v wasm-bindgen 2>/dev/null || true); \
	if [ -n "$$WBG" ]; then true; \
	elif [ -x "$(WASM_BINDGEN)" ]; then WBG="$(WASM_BINDGEN)"; \
	else echo "wasm-bindgen not found (not on PATH and not at $(WASM_BINDGEN)); install with: cargo install wasm-bindgen-cli"; exit 1; fi; \
	echo "Using wasm-bindgen: $$WBG"; \
	rustup target add $(WASM_TARGET); \
	cargo build --release --lib --target $(WASM_TARGET); \
	mkdir -p $(WASM_DIR); \
	"$$WBG" --target web --out-dir $(WASM_DIR) target/$(WASM_TARGET)/release/stlwrap.wasm

web: wasm

serve-web: web
	python3 -m http.server 8000 --directory $(WEB_DIR)

install:
	cp stlwrap /usr/bin/stlwrap

clean:
	rm -f stlwrap
	rm -rf $(WASM_DIR)
