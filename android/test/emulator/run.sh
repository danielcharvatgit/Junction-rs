#!/bin/sh
# End-to-end test of the APK on an Android 14 emulator: boots the AVD
# headless, installs the APK and drives it with adb (e2e.py). Runs in an image
# with the Android emulator and an AVD named "t" (e.g. Luminance-rs's
# luminance-rs-emu), with KVM; both directories must be on a local disk:
#   docker run --rm --device /dev/kvm -v "$PWD/android/test/emulator:/e2e:ro" \
#       -v /local/dir/with/apk:/d:ro luminance-rs-emu sh /e2e/run.sh
export PATH=$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$PATH
emulator -avd t -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect -accel on >/tmp/emu.log 2>&1 &
python3 /e2e/e2e.py "$(ls /d/junction-rs-*.apk | tail -n1)"
rc=$?
adb emu kill >/dev/null 2>&1
exit $rc
