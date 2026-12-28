# Mac test result

Tested commit: `2cb40d00ec8e112e3eccb4d952a4196295ad4e32`

`uname -s`: Darwin

## Step 1

Command: `git rev-parse HEAD; sw_vers; xcodebuild -version`

Exit code: 0

Time: 0.14s

Output:

```
2cb40d00ec8e112e3eccb4d952a4196295ad4e32
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

## Step 2

Command: `rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0`

Exit code: 0

Time: 14.87s

## Step 3

Command: `brew install ffmpeg`

Exit code: 0

Time: 12.00s

Note: ffmpeg 9.1_1 was already installed and up-to-date.

## Step 4

Command: `cargo test --release --locked -- --test-threads=1` with the service address unset

Exit code: 0

Time: 945.67s

Test result lines:

```
test result: ok. 843 passed; 0 failed; 29 ignored; 0 measured; 0 filtered out; finished in 808.50s
```

Failed tests: none

## Step 5

Command: print the constructed service address, then `cargo test --release --locked -- --test-threads=1`

Exit code: 0

Time: 854.32s

Printed address: `https://api.example.com`

Test result lines:

```
test result: ok. 840 passed; 0 failed; 32 ignored; 0 measured; 0 filtered out; finished in 798.74s
```

Failed tests: none

## Step 6

Command: `scripts/build-app.sh` with the service address unset

Exit code: 0

Time: 26.31s

Output:

```
built dist/OpenWhy.app
```

PASS
