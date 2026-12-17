# Kestrel for Android

A native Android **home launcher** and **Car Mode** for Kestrel OS, in the same "Tactile Obsidian" look as the
desktop shell. Kotlin + Jetpack Compose, single activity, no Google Play Services, no analytics.

Status: **Tier 1, no root.** The launcher runs locally and offline. Connect your own **Kestrel Metal**
(`kestrel-runner --serve`, see [`docs/METAL.md`](../../docs/METAL.md)) and anything that isn't a local command goes to
your agents. The only network traffic is to that runner, and only when you send it a command.

## What it does

**Launcher**

- Registers as a HOME app (`MAIN` + `HOME` + `DEFAULT`), so it can be your default launcher.
- Home: large thin clock and date, a command bar, the floating voice orb and a dock of up to 5 pinned apps.
- App drawer: swipe up (or tap the grid button). Real installed apps from `PackageManager`, alphabetical with letter
  headers, fuzzy search (Enter launches the top hit). Long-press an app to pin it to or unpin it from the dock, or to
  open App info. Long-press a dock icon to unpin it. The list refreshes itself when apps are installed or removed.
- Voice orb: tap to talk. It uses Android's `SpeechRecognizer`, on-device when the device has an on-device engine
  (Android 12+), and otherwise the system recognizer with "prefer offline". The microphone permission is requested
  the first time you tap; if you deny it you can still type commands.
- Local commands (work offline):
  - `open <app>`, `launch <app>`, `start <app>`: fuzzy-matched against installed app names ("open spotfy" finds
    Spotify, "you tube" finds YouTube, "ym" finds YouTube Music).
  - `car mode` / `exit car mode`, `settings`, `home`, `all apps`, `maps` / `navigation`, `music`.
  - Anything else goes to your Kestrel server when you're signed in (Settings → Kestrel Metal: the server's URL,
    then your Kestrel username and password, or Create account). The reply appears on the home screen. Actions that would need your
    approval are never approved from the phone; they come back as "Needs you on the desktop". Without a
    connection the app says so and keeps the command in the local history (clock icon), which never leaves the
    device.
- Ghost-Tabs drawer (tab icon, or swipe in from the right edge): an empty state that explains what Ghost-Tabs are.
- Settings: accent colour (Signal Orange, Acid Lime, Archival Bone, Ember, Glacier), "Set as default launcher",
  Start in Car Mode, Night-red display, microphone status, Kestrel Metal (URL and sign-in; only the session is kept, encrypted with
  an Android Keystore key, and plain http is refused except to loopback, LAN and tailnet hosts), about.

**Car Mode**: the CarPlay / Android Auto plan

- Landscape-first, immersive full screen, screen kept on. Big type, every touch target at least 76dp.
- Left ~65%: navigation panel with a large **Open Maps** button that opens your default navigation app through a plain
  `geo:` intent (Organic Maps, OsmAnd, Google Maps, … whichever you use).
- Right column: clock, voice orb, **Media** (your default music app), Night/Day, Driving/Parked, **Exit Car Mode**.
- **Night-red**: dim red on pure black for night driving.
- **Driving** (the default every time Car Mode opens): voice and big buttons only. No text entry, no app drawer,
  no settings, no lists. Back is ignored so a stray tap can't drop you onto a dense screen. Switch to **Parked** to
  type a command.
- Speed gating is designed but **not** in this build, and no location permission is requested. The plan is to
  observe GNSS speed while Car Mode is visible and force Driving above ~8 km/h, with hysteresis. The design is in
  `ui/car/CarModeScreen.kt`.
- **Start in Car Mode** makes Car Mode the start screen, so an AI box boots straight into it and Home returns to it.

Small or portrait screens get the same Car Mode content in scrolling columns instead of a squeezed layout.

## Build

Requirements: JDK 17 or newer, and the Android SDK with `platforms;android-36` and `build-tools;36.0.0`.

```bash
cd apps/android
echo "sdk.dir=/path/to/android-sdk" > local.properties   # or export ANDROID_HOME
./gradlew assembleDebug testDebugUnitTest
# → app/build/outputs/apk/debug/app-debug.apk
```

`local.properties`, build outputs and the SDK are git-ignored. CI (`.github/workflows/android.yml`) runs the same
command on every change under `apps/android/` and uploads the debug APK as an artifact.

Tests (`app/src/test`, on the JVM):

- `FuzzyMatcherTest`, `CommandParserTest`, `LogicTest`: app matching, command parsing, history encoding, gateway URL
  validation, drawer grouping.
- `LauncherSmokeTest` (Robolectric, API 29 and 36): renders the real UI and walks Home → command bar → drawer →
  Ghost-Tabs → history → Settings → Car Mode → recreate, on a device with no apps, no speech recognizer and no maps
  app.
- `LayoutFitTest` (Robolectric, native graphics): checks that no tappable element is squashed on a small phone, a
  phone (portrait and landscape), a tablet and two car head-unit sizes, and that Car Mode targets are at least 76dp.

## Install

```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

## Set as default launcher

Press Home and choose **Kestrel → Always**, or open Kestrel → Settings → **Set as default launcher**. That opens
Android's *Default home app* screen; pick Kestrel there. To go back, choose your previous launcher on the same screen.

## Put it on a CarPlay / Android Auto AI box

The wireless "AI boxes" (Carlinkit Tbox / Ai Box, Ottocast, and similar) run a full Android build and mirror it to
the car's factory screen over CarPlay or Android Auto. Kestrel runs on the box like any other Android app:

1. **Get the APK onto the box.** Either enable developer options and USB/Wi-Fi debugging in the box's Android
   settings and run `adb install -r app-debug.apk` (`adb connect <box-ip>:5555` over Wi-Fi), or copy the APK to a
   USB stick / SD card and open it with the box's file manager (allow "install unknown apps" for it).
2. **Make Kestrel the home app**: Settings → Apps → Default apps → Home app → Kestrel (the path varies by box).
3. **Boot into Car Mode**: Kestrel → Settings → turn on **Start in Car Mode**. From now on the box starts in Car Mode
   and the Home button returns to it.
4. Optional: install an offline navigation app (Organic Maps, OsmAnd) and a music app so **Open Maps** and
   **Media** have something to open. Kestrel tells you if either is missing.
5. Grant the microphone when first asked. If the box has no speech recognizer, Kestrel says so and the buttons
   still work.

Boxes differ a lot. Some reserve the Home button for their own launcher or limit which apps can be default. In that
case, start Kestrel from the box's app list and use Car Mode directly.

## Layout

```
app/src/main/java/sh/kestrel/android/
  MainActivity.kt          single activity (HOME + LAUNCHER), forwards Home presses
  KestrelApp.kt            process-wide repositories
  command/                 pure Kotlin: CommandParser, FuzzyMatcher (unit-tested)
  data/                    AppRepository (PackageManager), SettingsRepository (DataStore)
  voice/                   VoiceRecognizer: SpeechRecognizer wrapper with honest error states
  ui/                      LauncherViewModel (SavedStateHandle nav), KestrelRoot, SystemIntents
  ui/theme/                Obsidian palette + night-red palette, the single accent
  ui/components/           orb, glyph, buttons, cards, clock
  ui/home|drawer|settings|car/
```

## Permissions

| Permission           | Why                                                                                              |
| -------------------- | ------------------------------------------------------------------------------------------------ |
| `RECORD_AUDIO`       | The voice orb. Requested at runtime, only when you tap the orb. Denial is handled.                |
| `QUERY_ALL_PACKAGES` | A launcher has to list and launch every installed app. This is the documented use for it.        |

There is no `INTERNET` permission. Nothing in Tier 1 makes network requests. When the cloud gateway ships, it will
be added along with the code that uses it.

## Versions

AGP 9.5 (built-in Kotlin) · Kotlin 2.4 · Gradle 9.9 · compileSdk/targetSdk 36 · minSdk 29. The AndroidX versions are
the newest stable releases that still build against compileSdk 36: Compose 1.12+, core 1.19+ and lifecycle 2.11+
need compileSdk 37. See the note in `gradle/libs.versions.toml`.
