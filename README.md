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

### Tracker

Clear `B2:B`, `E2:E`, and `G1:K1` on `Artifacts`. Select the cell before
pasting each block. Allow access to the feed if Sheets prompts.

`B2`

```text
=LET(feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv"),icon,LAMBDA(url,IF(url="","",IMAGE(url))),chars,FILTER(CHOOSECOLS(feed,2,3),REGEXMATCH(CHOOSECOLS(feed,1),"^character:")),names,MAP(CHOOSECOLS(chars,1),LAMBDA(name,LOWER(name))),urls,CHOOSECOLS(chars,2),MAP(D2:D,LAMBDA(entry,IF(TRIM(entry)="","",LET(name,LOWER(TRIM(entry)),exact,XLOOKUP(name,names,urls,""),IF(exact<>"",icon(exact),LET(matches,IFNA(FILTER(urls,MAP(names,LAMBDA(full,ISNUMBER(FIND(name,full))))),""),IF(ROWS(matches)=1,icon(INDEX(matches,1)),""))))))))
```

`E1` (paste the whole line into the grid to fill `E1:G1`)

```text
=LET(feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv"),icon,LAMBDA(url,IF(url="","",IMAGE(url))),sets,FILTER(CHOOSECOLS(feed,2,3),REGEXMATCH(CHOOSECOLS(feed,1),"^set:")),names,MAP(CHOOSECOLS(sets,1),LAMBDA(name,LOWER(name))),urls,CHOOSECOLS(sets,2),initials,MAP(names,LAMBDA(name,JOIN("",ARRAYFORMULA(LEFT(SPLIT(name," "),1))))),VSTACK("",MAP(F2:F,LAMBDA(entry,IF(OR(NOT(ISTEXT(entry)),entry=""),"",LET(label,LOWER(TRIM(REGEXREPLACE(entry,"\s*\([^()]*\)\s*$|\n[\s\S]*$",""))),name,SWITCH(label,"gladiator","gladiator's finale","noblesse","noblesse oblige","maiden","maiden beloved","vv","viridescent venerer","petra","archaic petra","bolides","retracing bolide","crimson witch","crimson witch of flames","tenacity","tenacity of the millelith","shime","shimenawa's reminiscence","emblem","emblem of severed fate","husk","husk of opulent dreams","clam","ocean-hued clam","deepwood","deepwood memories","gilded","gilded dreams","mhunter","marechaussee hunter","codex","obsidian codex","night sky","night of the sky's unveiling","silken moon","silken moon's serenade","aubade","aubade of morningstar and moon",label),exact,XLOOKUP(name,names,urls,""),short,TRIM(REGEXREPLACE(name,"[^a-z0-9]+"," ")),IF(exact<>"",icon(exact),IF(short="","",LET(pattern,"\b"&SUBSTITUTE(short," ",".*\b"),matches,IFNA(FILTER(urls,(initials=name)+MAP(names,LAMBDA(full,REGEXMATCH(full,pattern)))),""),IF(ROWS(matches)=1,icon(INDEX(matches,1)),""))))))))))	Set	=LET(feed,IMPORTDATA("https://lambda.chrisdown.name/genshin/artifacts.csv"),urls,FILTER(CHOOSECOLS(feed,3),REGEXMATCH(CHOOSECOLS(feed,1),"^slot:")),ARRAY_CONSTRAIN(MAP(TRANSPOSE(urls),LAMBDA(url,IF(url="","",IMAGE(url)))),1,5))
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
