# Mac test result

Tested commit: `e11afe081dc8804ba529ce58ca2779d03a8894be`

`uname -s`: Darwin

## Step 1

Command: `git rev-parse HEAD; sw_vers; xcodebuild -version`

Exit code: 0

Time: 0.165s

Output:

```
e11afe081dc8804ba529ce58ca2779d03a8894be
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

## Step 2

Command: `rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0`

Exit code: 0

Time: 10.202s

## Step 3

Command: `brew install ffmpeg`

Exit code: 0

Time: 15.682s

ffmpeg was already installed and up to date.

## Step 4

The service address was unset, then: `cargo test --release --locked -- --test-threads=1`

Exit code: 0

Time: 942.255s

Test result lines:

```
test result: ok. 866 passed; 0 failed; 30 ignored; 0 measured; 0 filtered out; finished in 839.57s
```

Failed tests: none

## Step 5

The service address was set to the constructed example URL and printed, then: `cargo test --release --locked -- --test-threads=1`

Exit code: 0

Time: 864.596s

Test result lines:

```
test result: ok. 863 passed; 0 failed; 33 ignored; 0 measured; 0 filtered out; finished in 827.88s
```

Failed tests: none

## Step 6

The service address was unset, then: `scripts/build-app.sh`

Exit code: 0

Time: 19.018s

The script finished with `built dist/OpenWhy.app`.

PASS
