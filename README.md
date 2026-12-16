# Genshin Impact lambda stuff

## Run

```text
=IMPORTDATA("https://lambda.chrisdown.name/genshin/event-five-stars.csv")
```

## Deploy


```bash
cargo test --workspace --locked --manifest-path publisher/Cargo.toml
cargo clippy --workspace --locked --manifest-path publisher/Cargo.toml --all-targets -- -D warnings
sam validate --lint --region us-east-1
sam build --region us-east-1
sam deploy --stack-name genshin-feed --region us-east-1 --resolve-s3 \
    --capabilities CAPABILITY_IAM
publisher=$(aws cloudformation describe-stacks --stack-name genshin-feed \
    --region us-east-1 --query 'Stacks[0].Outputs[?OutputKey==`PublisherName`].OutputValue | [0]' \
    --output text)
aws lambda invoke --region us-east-1 --function-name "$publisher" \
    --payload '{}' --cli-binary-format raw-in-base64-out refresh.json
cat refresh.json
hosted_zone=$(aws route53 list-hosted-zones-by-name --dns-name chrisdown.name \
    --query 'HostedZones[?Name==`chrisdown.name.` && Config.PrivateZone==`false`].Id | [0]' \
    --output text)
sam deploy --stack-name genshin-feed --region us-east-1 --resolve-s3 \
    --capabilities CAPABILITY_IAM \
    --parameter-overrides PublishDomain=true HostedZoneId="${hosted_zone##*/}"
```
