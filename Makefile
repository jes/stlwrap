all: stlwrap

WEB_DIR=web
WASM_DIR=$(WEB_DIR)/wasm
WASM_TARGET=wasm32-unknown-unknown

stlwrap: src/*.rs
	cargo build --release && cp target/release/stlwrap .

wasm:
	command -v wasm-bindgen >/dev/null || (echo "wasm-bindgen not found; install with: cargo install wasm-bindgen-cli" && exit 1)
	rustup target add $(WASM_TARGET)
	cargo build --release --lib --target $(WASM_TARGET)
	mkdir -p $(WASM_DIR)
	wasm-bindgen --target web --out-dir $(WASM_DIR) target/$(WASM_TARGET)/release/stlwrap.wasm

web: wasm

serve-web: web
	python3 -m http.server 8000 --directory $(WEB_DIR)

install:
	cp stlwrap /usr/bin/stlwrap

clean:
	rm -f stlwrap
	rm -rf $(WASM_DIR)
