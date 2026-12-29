# Mac test result

Tested repository: openiv
Tested commit: d20737a89a60599d68dfe56cd567459947244431
Triggering commit message first line: Measure where a practice's sound gets late (never to be merged)
Choice: anything else, so this repository at the triggering commit
uname -s: Darwin

## Step 1

### git rev-parse HEAD
Exit code: 0
Time: 0.033s
Output:
```
d20737a89a60599d68dfe56cd567459947244431
```

### sw_vers
Exit code: 0
Time: 0.036s
Output:
```
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
```

### xcodebuild -version
Exit code: 0
Time: 0.163s
Output:
```
Xcode 27.2
Build version 27B52
```

## Step 2

### rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0
Exit code: 0
Time: 18.475s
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

## Step 3a

### brew install ffmpeg
Exit code: 0
Time: 12.681s
No test result lines.
No SKIPPED lines.

## Step 3b

### cargo test --release --locked -- --test-threads=1
Exit code: 101
Time: 1539.417s
Test result lines:
```
test result: FAILED. 1003 passed; 1 failed; 32 ignored; 0 measured; 0 filtered out; finished in 1390.93s
```
No SKIPPED lines.

Failed test output:
```
failures:

---- interview::ear::run_tests::a_practices_question_is_theirs_and_on_time stdout ----

thread 'interview::ear::run_tests::a_practices_question_is_theirs_and_on_time' (39455) panicked at src/interview/ear/run_tests.rs:1084:5:
MEASURED offs 0.020 0.020 0.020 0.020 0.020 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.018 0.018 0.018 0.018 0.018 0.018 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.015 0.015 0.015 0.015 0.015 0.015 0.015 0.015 0.015 0.015 0.014 0.014 0.014 0.014 0.014 0.014 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.012 0.012 0.012 0.012 0.012 0.012 0.011 0.011 0.011 0.011 0.011 0.011 0.011 0.010 0.010 0.010
MEASURED off 0.020 stood 0.010: ask before its sleep 0@0.56, ask turn 45@0.26, asked at (ms since the sound's own time) 0@0.00, ear hear 0@2.25, ear levels 0@1.68, ear next 18@0.43, ear push 0@0.12
MEASURED off 0.020 stood 0.011: ask before its sleep 0@2.03, ask turn 48@0.23, asked at (ms since the sound's own time) 0@0.00, ear hear 0@2.21, ear levels 0@1.85, ear next 23@0.50, ear push 0@0.92
MEASURED off 0.020 stood 0.010: ask before its sleep 0@1.12, ask turn 46@0.26, asked at (ms since the sound's own time) 0@0.22, ear hear 0@2.25, ear levels 0@2.20, ear next 17@1.21, ear push 0@2.28
MEASURED off 0.020 stood 0.011: ask before its sleep 0@1.75, ask turn 50@0.24, asked at (ms since the sound's own time) 0@0.19, ear hear 0@2.23, ear levels 0@1.18, ear next 21@2.02, ear push 0@2.24
MEASURED off 0.020 stood 0.010: ask before its sleep 0@1.32, ask turn 40@0.25, asked at (ms since the sound's own time) 0@0.21, ear hear 0@2.25, ear levels 0@2.17, ear next 17@1.81, ear push 0@0.08
MEASURED off 0.019 stood 0.011: ask before its sleep 0@1.93, ask turn 43@0.25, asked at (ms since the sound's own time) 0@0.00, ear hear 0@2.23, ear levels 0@1.49, ear next 21@0.58, ear push 0@2.02
MEASURED off 0.010 stood 0.011: ask before its sleep 0@1.51, ask turn 42@0.24, asked at (ms since the sound's own time) 0@0.20, ear hear 0@2.20, ear levels 0@1.48, ear next 23@1.37, ear push 0@1.29
MEASURED off 0.010 stood 0.011: ask before its sleep 0@0.22, ask turn 35@0.26, asked at (ms since the sound's own time) 0@0.22, ear hear 0@2.26, ear levels 0@0.11, ear next 23@2.14, ear push 0@0.86


failures:
    interview::ear::run_tests::a_practices_question_is_theirs_and_on_time
```

## Step 3c

### cargo test --release --locked -- --test-threads=1
Exit code: 101
Time: 1400.897s
Test result lines:
```
test result: FAILED. 1000 passed; 1 failed; 35 ignored; 0 measured; 0 filtered out; finished in 1354.93s
```
No SKIPPED lines.

Failed test output:
```
failures:

---- interview::ear::run_tests::a_practices_question_is_theirs_and_on_time stdout ----

thread 'interview::ear::run_tests::a_practices_question_is_theirs_and_on_time' (78481) panicked at src/interview/ear/run_tests.rs:1084:5:
MEASURED offs 0.020 0.020 0.020 0.020 0.020 0.020 0.020 0.020 0.020 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.019 0.018 0.018 0.018 0.018 0.018 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.017 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.016 0.015 0.015 0.015 0.015 0.015 0.015 0.014 0.014 0.014 0.014 0.014 0.014 0.014 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.013 0.012 0.012 0.012 0.012 0.012 0.012 0.012 0.012 0.012 0.011 0.011 0.011 0.011 0.010 0.010 0.010 0.010 0.010 0.010 0.009 0.009
MEASURED off 0.020 stood 0.011: ask before its sleep 0@1.70, ask turn 54@0.23, asked at (ms since the sound's own time) 0@0.00, ear hear 0@2.21, ear levels 0@1.25, ear next 19@1.03, ear push 0@1.70
MEASURED off 0.020 stood 0.011: ask before its sleep 0@1.50, ask turn 50@0.23, asked at (ms since the sound's own time) 0@0.18, ear hear 0@2.21, ear levels 0@0.44, ear next 23@2.25, ear push 0@1.15
MEASURED off 0.020 stood 0.011: ask before its sleep 0@0.95, ask turn 51@0.24, asked at (ms since the sound's own time) 0@0.00, ear hear 0@2.22, ear levels 0@1.49, ear next 20@1.12, ear push 0@1.74
MEASURED off 0.020 stood 0.010: ask before its sleep 0@0.32, ask turn 41@0.24, asked at (ms since the sound's own time) 0@0.20, ear hear 0@2.23, ear levels 0@0.60, ear next 17@2.25, ear push 0@1.26
MEASURED off 0.020 stood 0.011: ask before its sleep 0@1.90, ask turn 49@0.28, asked at (ms since the sound's own time) 0@0.23, ear hear 0@2.28, ear levels 0@1.37, ear next 22@2.28, ear push 0@0.68
MEASURED off 0.020 stood 0.011: ask before its sleep 0@1.52, ask turn 46@0.24, asked at (ms since the sound's own time) 0@0.00, ear hear 0@2.22, ear levels 0@1.13, ear next 19@1.94, ear push 0@1.19
MEASURED off 0.009 stood 0.011: ask before its sleep 0@0.19, ask turn 39@0.22, asked at (ms since the sound's own time) 0@0.19, ear hear 0@2.21, ear levels 0@0.47, ear next 21@0.94, ear push 0@1.22
MEASURED off 0.009 stood 0.011: ask before its sleep 0@0.50, ask turn 39@0.24, asked at (ms since the sound's own time) 0@0.20, ear hear 0@2.22, ear levels 0@2.26, ear next 23@0.70, ear push 0@0.96


failures:
    interview::ear::run_tests::a_practices_question_is_theirs_and_on_time
```

## Step 3d

### scripts/build-app.sh
Exit code: 0
Time: 26.53s
No test result lines.
No SKIPPED lines.
Output:
```
   Compiling openwhy v0.4.1
    Finished `release` profile [optimized + debuginfo] target(s) in 20.54s
sparkle.tar.xz: OK
Autoupdate: replacing existing signature
Updater.app: replacing existing signature
Sparkle.framework: replacing existing signature
openwhy-transcriber: replacing existing signature
interview-transcriber: replacing existing signature
OpenWhy.app: replacing existing signature
built dist/OpenWhy.app
```

FAIL
