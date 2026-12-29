# Mac test result

Tested repository: openiv
Tested commit: 27e17ca6ea49383605d025fb74969e1c4ab8a1b8
Triggering commit message first line did not start with `mac-test `, so this repository was tested at the commit that triggered the run.

## Step 1: git rev-parse HEAD; sw_vers; xcodebuild -version

Exit code: 0
Time: 0.152s

```
27e17ca6ea49383605d025fb74969e1c4ab8a1b8
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

No `test result` lines.
No lines starting with `SKIPPED`.
No failed tests.

## Step 2: rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0

Exit code: 0
Time: 11.028s

No `test result` lines.
No lines starting with `SKIPPED`.
No failed tests.

## Step 3a: brew install ffmpeg

Exit code: 0
Time: 11.435s

No `test result` lines.
No lines starting with `SKIPPED`.
No failed tests.

## Step 3b: cargo test --release --locked -- --test-threads=1 (default build)

Exit code: 0
Time: 1260.297s

```
test result: ok. 1005 passed; 0 failed; 32 ignored; 0 measured; 0 filtered out; finished in 1143.07s
```

No lines starting with `SKIPPED`.
No failed tests.

## Step 3c: cargo test --release --locked -- --test-threads=1 (service build)

Exit code: 0
Time: 1185.033s

```
test result: ok. 1002 passed; 0 failed; 35 ignored; 0 measured; 0 filtered out; finished in 1142.69s
```

No lines starting with `SKIPPED`.
No failed tests.

## Step 3d: scripts/build-app.sh

Exit code: 0
Time: 23.416s

No `test result` lines.
No lines starting with `SKIPPED`.
No failed tests.

PASS
