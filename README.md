# Detee enclave manager


Generate mrsigner key

```
openssl genrsa -3 -out signing_key.pem 3072
```

// 97740E095638D7263A6A9EFE7300B563CE185948CC527047CBE3B9FE4A6D526B
// F0691BD4A8F86EF6FEB4772C493588B59F904858FE84FF53835EFF7655187C6C

Before cargo build, run this for cargo to authenticate with Gitea:
`eval "$(ssh-agent -s)" && ssh-add ~/.ssh/id_ed25519`