# Genshin Impact lambda stuff

## Run

`A1`

```text
=IMPORTDATA("https://lambda.chrisdown.name/genshin/event-five-stars.csv")
```

`K1`

```text
=MAP(A1:A,LAMBDA(url,IF(url="Icon URL","Portrait",IF(url="","",IMAGE(url)))))
```

## Artifacts

```text
=LET(feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv"),HSTACK(CHOOSECOLS(feed,1,2),MAP(CHOOSECOLS(feed,3),LAMBDA(url,IF(url="Image URL","Icon",IF(url="","",IMAGE(url)))))))
```

### Tracker

`Artifact Icons!A1`

```text
=IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv")
```

`B2`

```text
=MAP(D2:D,LAMBDA(entry,IF(entry="","",LET(url,XLOOKUP("character:"&TRIM(entry),'Artifact Icons'!$A$2:$A,'Artifact Icons'!$C$2:$C,""),IF(url="","",IMAGE(url))))))
```

`E2` (full set names in `F`)

```text
=MAP(F2:F,LAMBDA(entry,IF(entry="","",LET(url,XLOOKUP("set:"&TRIM(entry),'Artifact Icons'!$A$2:$A,'Artifact Icons'!$C$2:$C,""),IF(url="","",IMAGE(url))))))
```

`G1`

```text
=MAP({"Flower of Life","Plume of Death","Sands of Eon","Goblet of Eonothem","Circlet of Logos"},LAMBDA(slot,IMAGE(XLOOKUP("slot:"&slot,'Artifact Icons'!$A$2:$A,'Artifact Icons'!$C$2:$C))))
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
