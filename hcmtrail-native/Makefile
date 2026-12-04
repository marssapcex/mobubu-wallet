# Lệnh chuẩn cho repo này. `make help` để xem danh sách.
NPM ?= npm
FORGE ?= forge
SOLC ?= solc

.PHONY: help install build test stark audit wasm proof browser size clean

help:
	@echo "install  - npm i"
	@echo "build    - biên dịch pool + staking (npm solc), in kích thước"
	@echo "test     - 22 test JS"
	@echo "stark    - kiểm pin zk-STARK + vector (không cần toolchain)"
	@echo "audit    - 34 test Forge (cần forge + solc 0.8.24)"
	@echo "wasm     - build prover.wasm (cần rustc 1.88.0 + wasm32-unknown-unknown)"
	@echo "proof    - proof thật end-to-end (~330 s, cần wasm)"
	@echo "browser  - prover trong Chromium thật (cần PROVER_BROWSER=1 + libnss)"

install:
	$(NPM) i

build:
	$(NPM) run build:pool:legacy

test:
	$(NPM) test

stark:
	$(NPM) run check:stark

audit:
	$(FORGE) test --offline --use "$$(command -v $(SOLC))" --threads 1 \
	  --no-match-contract '^StatefulInvariantTest$$' --summary
	FOUNDRY_PROFILE=stateful $(FORGE) test --offline --use "$$(command -v $(SOLC))" --threads 1 \
	  --match-contract '^StatefulInvariantTest$$' --summary

wasm:
	$(NPM) run build:pool:legacy:wasm

proof:
	$(NPM) run test:pool:key

browser:
	PROVER_BROWSER=1 $(NPM) run test:prover:browser

size:
	@$(NPM) run build:pool:legacy 2>&1 | tail -n 1

clean:
	rm -rf build node_modules
