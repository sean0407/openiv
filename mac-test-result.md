# Mac test result

Tested repository: sean0407/interview-audio
Tested commit: e91ec3388d17fc55e9f5df40c562576d96a3904c

## Step 1: git rev-parse HEAD; sw_vers; xcodebuild -version

Exit code: 0
Time: 0.106s

```
e91ec3388d17fc55e9f5df40c562576d96a3904c
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

## Step 2: rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0

Exit code: 0
Time: 10.518s

## Step 3a: cargo test --locked

Exit code: 0
Time: 134.133s

test result lines:

```
test result: ok. 162 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 42.10s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 24 passed; 0 failed; 6 ignored; 0 measured; 0 filtered out; finished in 3.41s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 13.04s
test result: ok. 99 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 26.74s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.31s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

SKIPPED lines:

```
SKIPPED a_session_leaves_no_program_behind: macOS has no speech model for zh-TW on this Mac
SKIPPED a_program_that_dies_is_failed_and_harms_nothing: macOS has no speech model for zh-TW on this Mac
SKIPPED an_app_that_crashes_leaves_no_program_behind: macOS has no speech model for zh-TW on this Mac
SKIPPED a_dead_program_doesnt_take_an_app_with_it: macOS has no speech model for zh-TW on this Mac
SKIPPED dropping_it_ends_its_program_whatever_it_is_doing: macOS has no speech model for zh-TW on this Mac
SKIPPED finish_gives_the_last_words: macOS has no speech model for en-US on this Mac
SKIPPED finish_returns_whatever_its_program_does: macOS has no speech model for zh-TW on this Mac
SKIPPED it_changes_to_the_language_that_is_spoken: macOS has no speech model for zh-TW on this Mac
SKIPPED it_does_what_any_engine_has_to: macOS has no speech model for zh-TW on this Mac
SKIPPED no_sound_is_written_to_a_file: macOS has no speech model for zh-TW on this Mac
SKIPPED same_as_openiv_as_it_is_spoken: macOS has no speech model for zh-TW on this Mac
SKIPPED same_as_openiv_at_length_in_chinese: macOS has no speech model for zh-TW on this Mac
SKIPPED same_as_openiv_at_length_in_english: macOS has no speech model for en-US on this Mac
SKIPPED same_as_openiv_from_the_microphone_side: macOS has no speech model for en-US on this Mac
SKIPPED same_as_openiv_in_chinese: macOS has no speech model for zh-TW on this Mac
SKIPPED same_as_openiv_in_english: macOS has no speech model for en-US on this Mac
SKIPPED same_as_openiv_with_english_terms_in_chinese: macOS has no speech model for zh-TW on this Mac
SKIPPED same_as_openiv_with_pauses: macOS has no speech model for zh-TW on this Mac
SKIPPED same_as_openiv_with_terms_in_english: macOS has no speech model for en-US on this Mac
SKIPPED two_minutes_at_once_are_all_written_down_in_chinese: macOS has no speech model for zh-TW on this Mac
SKIPPED two_minutes_at_once_are_all_written_down_in_english: macOS has no speech model for en-US on this Mac
```

Failed tests: none

## Step 3b: cargo test --release --locked --lib two_hours -- --ignored

Exit code: 0
Time: 21.109s

test result lines:

```
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 160 filtered out; finished in 6.56s
```

SKIPPED lines: none

Failed tests: none

## Step 3c: cargo test --release --locked --lib release_build

Exit code: 0
Time: 0.117s

test result lines:

```
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 160 filtered out; finished in 0.00s
```

SKIPPED lines: none

Failed tests: none

PASS
