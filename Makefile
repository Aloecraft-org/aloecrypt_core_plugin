ROOT_DIR:=$(shell dirname $(realpath $(firstword $(MAKEFILE_LIST))))
__TECHNO_PROJECT_FILE:=${ROOT_DIR}/.technoproj

-include ${ROOT_DIR}/script/version.mk

echo:
	@echo ${__TECHNO_PROJECT_FILE}
	@echo ${__VERSION}

generate:
	@python3 ./generator/gen_py.py

build:
	mkdir -p .generated
	cargo build --target=wasm32-wasip1 --profile=release
	cp ./target/wasm32-wasip1/release/aloecrypt_core_plugin.wasm ./.generated/aloecrypt_core.wasm