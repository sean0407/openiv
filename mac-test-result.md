# Mac test result

Tested repository: sean0407/openiv-interviewer
Tested commit: f1880a8d43a07ad1bef39804b44c0630a67dda03

## Step 1

Commands: git rev-parse HEAD; sw_vers; xcodebuild -version

Exit code: 0
Time: 0.137s

git rev-parse HEAD exit code: 0
```
f1880a8d43a07ad1bef39804b44c0630a67dda03
```

sw_vers exit code: 0
```
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
```

xcodebuild -version exit code: 0
```
Xcode 27.2
Build version 27B52
```

test result lines: none
SKIPPED lines: none
Failed tests: none

## Step 2

Command: rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0

Exit code: 0
Time: 13.621s

```
info: syncing channel updates for 1.101.0-aarch64-apple-darwin
info: latest update on 2026-12-24 for version 1.101.0 (4fe83d837 2026-12-22)
info: downloading 3 components

  1.101.0-aarch64-apple-darwin installed - rustc 1.101.0 (4fe83d837 2026-12-22)

info: checking for self-update (current version: 1.29.4)
info: using existing install for 1.101.0-aarch64-apple-darwin
info: default toolchain set to 1.101.0-aarch64-apple-darwin

  1.101.0-aarch64-apple-darwin unchanged - rustc 1.101.0 (4fe83d837 2026-12-22)
```

test result lines: none
SKIPPED lines: none
Failed tests: none

## Step 3

openiv-interviewer a. In folder desktop: cargo test --locked --workspace

Exit code: 0
Time: 107.508s

test result lines:
```
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.68s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.24s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.06s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.03s
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.01s
test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.03s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.79s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.11s
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

SKIPPED lines: none
Failed tests: none

PASS
