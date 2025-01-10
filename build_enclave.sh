#!/bin/bash
set -e

EXEC=$1

occlum-cargo build --release 
strip target/x86_64-unknown-linux-musl/release/dtpm


rm -rf manager_instance && mkdir manager_instance && cd manager_instance

cat > manager.yaml <<EOF
includes:
  - base.yaml
targets:
  - target: /bin
    copy:
      - files:
        - ../target/x86_64-unknown-linux-musl/release/dtpm
        # - /root/myprogram_03
  - target: /lib
    copy:
      - files:
        - /opt/occlum/toolchains/dcap_lib/musl/libocclum_dcap.so.0.1.0
        - /opt/occlum/toolchains/utils_lib/musl/libocclum_utils.so.0.1.0
EOF

occlum init && rm -rf image
cp ../Occlum.json ./
copy_bom -f ./manager.yaml --root image --include-dir /opt/occlum/etc/template
# TODO: "--enable-edmm Y" must be only for platforms that support SGX2
# TODO: make sure the bundle needs SGX2 to run since SGX1 is vulnerable to https://x.com/PratyushRT/status/1828183761055330373
occlum build --sign-key ../signing_key.pem
occlum package manager.tar.gz;

if [ "$EXEC" == "--run" ]; then
    occlum run /bin/dtpm
fi
