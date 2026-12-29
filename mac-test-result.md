# Mac test result

Tested repository: openiv
Tested commit: 80c4494b20f6ef4d2f4cedaf1d67be765fa45b0e

## Step 1

### git rev-parse HEAD
exit code: 0
time: 0.028s
```
80c4494b20f6ef4d2f4cedaf1d67be765fa45b0e
```

### sw_vers
exit code: 0
time: 0.034s
```
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
```

### xcodebuild -version
exit code: 0
time: 0.137s
```
Xcode 27.2
Build version 27B52
```

## Step 2

### rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0
exit code: 0
time: 19.126s

## Step 3a

### brew install ffmpeg
exit code: 0
time: 16.291s

## Step 3b

### cargo test --release --locked -- --test-threads=1
exit code: 0
time: 1337.330s
```
test result: ok. 1004 passed; 0 failed; 32 ignored; 0 measured; 0 filtered out; finished in 1182.63s
```
No lines starting with SKIPPED.
No failed tests.

## Step 3c

### cargo test --release --locked -- --test-threads=1
exit code: 0
time: 1221.358s
```
test result: ok. 1001 passed; 0 failed; 35 ignored; 0 measured; 0 filtered out; finished in 1164.40s
```
No lines starting with SKIPPED.
No failed tests.

## Step 3d

### scripts/build-app.sh
exit code: 0
time: 22.832s
No test result lines.
No lines starting with SKIPPED.
No failed tests.

PASS
