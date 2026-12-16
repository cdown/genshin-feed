# Genshin Impact lambda stuff

## Run

`A1`

```text
=LET(feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/event-five-stars.csv"),HSTACK(feed,MAP(CHOOSECOLS(feed,1),LAMBDA(url,IF(url="Icon URL","Portrait",IF(url="","",IMAGE(url)))))))
```

## Artifacts

```text
=LET(feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv"),HSTACK(CHOOSECOLS(feed,1,2),MAP(CHOOSECOLS(feed,3),LAMBDA(url,IF(url="Image URL","Icon",IF(url="","",IMAGE(url)))))))
```

### Tracker view

`A1` formula bar on a blank tab. Inputs in `Artifacts!D:R` (full set names in `F`).

```text
=LET(
  feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv"),
  keys,CHOOSECOLS(feed,1),
  urls,CHOOSECOLS(feed,3),
  icon,LAMBDA(url,IF(url="","",IMAGE(url))),
  slots,MAP(TRANSPOSE(FILTER(urls,REGEXMATCH(keys,"^slot:"))),icon),
  headers,HSTACK("Element","Character","Icon","Set",slots,"Talents","Farm?","Done as of","Optimized as of","Notes"),
  IF(COUNTIF(Artifacts!D2:D,"?*")=0,headers,
    LET(
      entries,FILTER(Artifacts!D2:R,Artifacts!D2:D<>""),
      characters,CHOOSECOLS(entries,1),
      sets,CHOOSECOLS(entries,3),
      icons,LAMBDA(kind,names,MAP(names,LAMBDA(name,icon(XLOOKUP(kind&TRIM(name),keys,urls,""))))),
      check,LAMBDA(value,IF(ISLOGICAL(value),IF(value,"☑","☐"),value)),
      dates,MAP(CHOOSECOLS(entries,13,14),LAMBDA(value,IF(ISNUMBER(value),TEXT(value,"m/d"),value))),
      VSTACK(headers,HSTACK(
        icons("character:",characters),characters,icons("set:",sets),sets,
        MAP(CHOOSECOLS(entries,4,5,6,7,8),check),CHOOSECOLS(entries,10),
        MAP(CHOOSECOLS(entries,11),check),dates,CHOOSECOLS(entries,15)
      ))
    )
  )
)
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
