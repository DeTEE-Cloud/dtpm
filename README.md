# Detee enclave manager

Generate mrsigner key

```
openssl genrsa -3 -out signing_key.pem 3072
```

// 97740E095638D7263A6A9EFE7300B563CE185948CC527047CBE3B9FE4A6D526B
// F0691BD4A8F86EF6FEB4772C493588B59F904858FE84FF53835EFF7655187C6C

Before cargo build, run this for cargo to authenticate with Gitea:
`eval "$(ssh-agent -s)" && ssh-add ~/.ssh/id_ed25519`

> docker run --name dtpm-enclave-container -p 34500:34500 -p 8000:8000 -p 8001:8001 --device /dev/sgx/enclave --device /dev/sgx/provision -it -v .:/root/project-dtpm noormohammedb/occlum-packager:v2

`apt remove protobuf-compiler -y; wget -O /tmp/protoc.zip https://github.com/protocolbuffers/protobuf/releases/download/v30.0/protoc-30.0-linux-x86_64.zip && unzip /tmp/protoc.zip -d /tmp &&  mv /tmp/bin/protoc /usr/bin/`
> cd ~/project-dtpm && ./build_enclave.sh --run
