# Mac test result

Tested repository: sean0407/openiv-interviewer
Tested commit: 133d511e59b2974d2779df33f8ac47a03809fdcc
Trigger commit: fc787dbd34238ad99d65bdced46f40fdc684693a

## Step 1

### git rev-parse HEAD
Exit code: 0
Time: 0.025s
Output:
```
133d511e59b2974d2779df33f8ac47a03809fdcc
```

### sw_vers
Exit code: 0
Time: 0.027s
Output:
```
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
```

### xcodebuild -version
Exit code: 0
Time: 0.118s
Output:
```
Xcode 27.2
Build version 27B52
```

## Step 2

### rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0
Exit code: 0
Time: 19.365s
Output:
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

## Step 3

### desktop: cargo test --locked --workspace
Exit code: 0
Time: 94.958s

test result lines:
```
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.18s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.07s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.94s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.79s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.01s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.57s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

SKIPPED lines: none

Failed tests: none

PASS
