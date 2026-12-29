# Mac test result

Tested repository: sean0407/openiv-interviewer
Tested commit: 5fe65066131ff92edd85c9efc2a444ca8d0a55a5
Trigger commit: 4288d28e45113f6003adf6012f8eb5cd448779b3
uname -s: Darwin

## Step 1: git rev-parse HEAD; sw_vers; xcodebuild -version

Exit code: 0
Time: 0.151s

```
5fe65066131ff92edd85c9efc2a444ca8d0a55a5
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

test result lines: none
SKIPPED lines: none
Failed tests: none

## Step 2: rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0

Exit code: 0
Time: 11.928s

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

## Step 3: desktop cargo test --locked --workspace

Exit code: 0
Time: 75.87s

test result lines:

```
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.68s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.49s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.06s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.03s
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.01s
test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.94s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.84s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.01s
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

SKIPPED lines: none
Failed tests: none

PASS
