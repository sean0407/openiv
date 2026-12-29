# Mac test result

Tested repository: sean0407/interview-audio
Tested commit: d906f5ba4141f0bc2ccb4348243380f941dd6ac9

## Step 1

Commands: `git rev-parse HEAD`; `sw_vers`; `xcodebuild -version`
Exit code: 0
Time: 0.246s

```
d906f5ba4141f0bc2ccb4348243380f941dd6ac9
ProductName:		macOS
ProductVersion:		26.6.2
BuildVersion:		25G83
Xcode 27.2
Build version 27B52
```

## Step 2

Command: `rustup toolchain install 1.101.0 --profile minimal && rustup default 1.101.0`
Exit code: 0
Time: 14.758s

## Step 3a

Command: `cargo test --locked`
Exit code: 0
Time: 139.828s

test result: ok. 201 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 42.19s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 24 passed; 0 failed; 6 ignored; 0 measured; 0 filtered out; finished in 5.64s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.83s
test result: ok. 99 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 26.76s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.33s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

SKIPPED a_dead_program_doesnt_take_an_app_with_it: macOS has no speech model for zh-TW on this Mac
SKIPPED a_program_that_dies_is_failed_and_harms_nothing: macOS has no speech model for zh-TW on this Mac
SKIPPED a_program_that_is_stuck_is_told_not_waited_for: macOS has no speech model for zh-TW on this Mac
SKIPPED a_session_leaves_no_program_behind: macOS has no speech model for zh-TW on this Mac
SKIPPED an_app_that_crashes_leaves_no_program_behind: macOS has no speech model for zh-TW on this Mactest a_session_leaves_no_program_behind ... ok
SKIPPED test an_app_that_crashes_leaves_no_program_behind ... ok
SKIPPED finish_gives_the_last_words: macOS has no speech model for en-US on this Mactest dropping_it_ends_its_program_whatever_it_is_doing ... ok
SKIPPED finish_returns_whatever_its_program_does: macOS has no speech model for zh-TW on this Mac
SKIPPED it_changes_to_the_language_that_is_spoken: macOS has no speech model for zh-TW on this Mac
SKIPPED test it_changes_to_the_language_that_is_spoken ... ok
SKIPPED no_sound_is_written_to_a_filetest it_does_what_any_engine_has_to ... ok
SKIPPED one_side_that_dies_leaves_the_other_alone: macOS has no speech model for zh-TW on this Mac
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

Failed tests: none

## Step 3b

Command: `cargo test --release --locked --lib two_hours -- --ignored`
Exit code: 0
Time: 24.676s

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 199 filtered out; finished in 7.25s

Failed tests: none

## Step 3c

Command: `cargo test --release --locked --lib release_build`
Exit code: 0
Time: 0.067s

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 199 filtered out; finished in 0.00s

Failed tests: none

PASS
