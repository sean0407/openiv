# Mac test result

Tested repository: openiv
Tested commit: 91a0f5bf9f3c693c050b9ba3ebb91bd58e4f9953

The trigger commit message first line did not start with `mac-test `, so this repository was tested at the commit that triggered the run.

## Step 1: git rev-parse HEAD; sw_vers; xcodebuild -version

Exit code: 0
Time: 0.111s

```
91a0f5bf9f3c693c050b9ba3ebb91bd58e4f9953
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

## Step 2: rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0

Exit code: 0
Time: 11.099s

## Step 3a: brew install ffmpeg

Exit code: 0
Time: 10.341s

## Step 3b: cargo test --release --locked -- --test-threads=1

Exit code: 0
Time: 1234.850s

test result: ok. 1003 passed; 0 failed; 32 ignored; 0 measured; 0 filtered out; finished in 1133.29s

No lines starting with SKIPPED.
No failed tests.

## Step 3c: cargo test --release --locked -- --test-threads=1

Printed URL: https://api.example.com

Exit code: 0
Time: 1165.652s

test result: ok. 1000 passed; 0 failed; 35 ignored; 0 measured; 0 filtered out; finished in 1125.83s

No lines starting with SKIPPED.
No failed tests.

## Step 3d: scripts/build-app.sh

Exit code: 0
Time: 19.523s

PASS
