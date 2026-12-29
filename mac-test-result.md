# Mac test result

Tested repository: sean0407/openiv-interviewer
Tested commit: 316a2cca3834a2ccf0c3d10346a74b9cb3978515
Trigger commit: 5070ae54af76a85588ffe87d3d73b094105f8b55
Trigger first line: mac-test openiv-interviewer 316a2cca3834a2ccf0c3d10346a74b9cb3978515

uname -s: Darwin

## Step 1

Commands: git rev-parse HEAD; sw_vers; xcodebuild -version
Exit code: 0
Time: 0.170s

git rev-parse HEAD:
316a2cca3834a2ccf0c3d10346a74b9cb3978515

sw_vers:
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83

xcodebuild -version:
Xcode 27.2
Build version 27B52

## Step 2

Command: rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0
Exit code: 0
Time: 10.095s

Output:
info: syncing channel updates for 1.101.0-aarch64-apple-darwin
info: latest update on 2026-12-24 for version 1.101.0 (4fe83d837 2026-12-22)
info: downloading 3 components

  1.101.0-aarch64-apple-darwin installed - rustc 1.101.0 (4fe83d837 2026-12-22)

info: checking for self-update (current version: 1.29.4)
info: using existing install for 1.101.0-aarch64-apple-darwin
info: default toolchain set to 1.101.0-aarch64-apple-darwin

  1.101.0-aarch64-apple-darwin unchanged - rustc 1.101.0 (4fe83d837 2026-12-22)

## Step 3a

Command: cargo test --locked --workspace
Directory: desktop
Exit code: 0
Time: 96.173s

test result lines:
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 9.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.18s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.05s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.03s
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.01s
test result: ok. 37 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.15s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.80s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.03s
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

SKIPPED lines: none

Failed tests: none

PASS
