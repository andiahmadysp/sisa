# Sisa: Product Requirements

Version 3.0 | 27 December 2026 | Owner: Andi | "Sisa" is a working name

## 1. Summary

Sisa answers one question: **how much can I still spend today?**

It is a personal Android app for one user on a Pixel. The app shows one number inside a tank of water. The water level is the money left for today. An expense is logged by speaking or by typing one short line, the category fills itself, and typing a price shows the effect before the money is spent.

`sisa_screens.html` shows every screen and is the visual reference. Numbers in it are sample data.

Changed from version 2.0:

1. The app UI is in English. Voice still listens in Indonesian.
2. A monthly cap with a daily limit that shrinks after overspending, plus a buffer.
3. One input bar replaces the two buttons, the category grid and the in-app keypad.
4. Voice saves at once, with Undo.
5. A new visual design: the water tank.
6. Projection and average are removed. The daily limit already carries that information.

## 2. Goals, non-goals, success

**Goals**

1. Log an expense in 5 seconds or less, with one hand.
2. Show a number that can change a buying decision, before buying.
3. Keep working when voice fails, when offline, and after skipped days.

**Non-goals**

No notification reading, no bank connection, no paid AI, no per-category budgets, no account balances, no receipt photos, no streaks, no push notifications, no public sign-up.

**Success after 30 days**

| Metric | Target |
|---|---|
| Days logged or marked "Nothing spent" | 24 of 30 |
| Median time from double tap to saved | 5 s or less |
| Voice attempts with the correct amount | 80% or more |
| Voice saves kept without Undo or edit | 90% or more, otherwise turn on "Ask before saving voice" |
| Entries needing a category fix (week 4) | 1 in 10 or fewer |
| Buying decisions changed by the number | at least 1 |

**Stop rule:** if fewer than 7 days are filled after 14 days, stop adding features and fix logging first.

## 3. Key decisions

| Topic | Decision | Reason |
|---|---|---|
| Platform | Android app first, web later | The Pixel is the daily device |
| UI | Kotlin, Jetpack Compose, Material 3 | Native, and the water tank is a custom drawing |
| Logic | Rust core shared by app and server | One parser, one categorizer, one budget formula |
| Server | Rust, Axum, SQLite on the VPS | Small and cheap to run |
| Data flow | Offline first, then sync | Saving never waits for the network |
| Input | One bar: type a line or speak | No mode to choose, no screen to open |
| Voice engine | Android on-device recognizer, `id-ID` | Free, no subscription, no model to host |
| Double tap | Quick Tap opens the "Speak" shortcut | Listening starts without touching the screen |
| Saving | Voice and Send save at once, with Undo | One action fewer than confirming |
| Categories | Filled in automatically, changed from the saved card | Never asked before saving |
| Budget | Monthly cap, daily limit recalculated every day | One number to decide with, and it reacts to overspending |
| Language | English UI, Indonesian speech | Strings stay in resources |

## 4. Research that shaped the design

| Finding | Design response | Source |
|---|---|---|
| 57.1% of former money trackers in one study quit because collecting data cost too much | Logging is one motion | 1 |
| Speech was 2.93 times faster than a phone keyboard for text in a lab test, but showed no advantage for numbers in another | Voice and typing are equal paths, typed lines stay short | 2, 3 |
| Phones are often held in one hand and used with the thumb | The input bar sits at the bottom | 4 |
| Showing less first and more on request lowers the learning load | Categories appear only when the saved card is tapped | 5 |
| Size, contrast and grouping create visual hierarchy | One large tank, one quieter card, one bar | 6 |
| Position and length are read more accurately than angle and area, and bars are glanced faster than radial bars | Water level and bar charts, no rings or pies | 7, 8 |
| Google reports that its expressive style helped people spot key elements up to 4 times faster | A large, shaped, colored hero | 9 |
| Undo suits reversible actions better than confirm dialogs | Save at once, offer Undo | 10 |
| Quick Tap can open an app shortcut while the phone is in use | Ship a "Speak" shortcut, no lock screen promise | 11, 12 |
| Touch targets should be at least 48 x 48 dp | All controls meet it | 13 |

These are findings from other apps and lab settings. They are not measurements of Sisa.

## 5. Input design

### 5.1 Ways to log

| Way | Effort | When |
|---|---|---|
| Double tap the phone, speak | Lowest | Default |
| Tap the microphone, speak | Low | App already open |
| Tap a repeat chip ("Kopi 18k") | Two taps | Same thing again |
| Type a line ("kopi 18"), press Send | Low | Quiet or crowded places |
| Fixed bill | None | Rent, internet, subscriptions |

### 5.2 Approaches that were tried

| Approach | Why it was dropped or kept |
|---|---|
| Two side-by-side buttons, Speak and Type | Forces a choice before doing anything |
| Keypad as the home screen | Took half the screen and hid the charts |
| Charts plus a sheet with category grid and keypad | Too much on screen at once |
| **One input bar with a microphone that turns into Send** | Kept. One place for both ways, the screen stays readable |

### 5.3 The input bar

1. The field shows "Type kopi 18". The square button next to it is the microphone.
2. Tapping the field opens the phone's keyboard and shows up to 3 repeat chips.
3. As soon as there is text, the microphone turns into Send.
4. While typing, the tank shows what would be left after the purchase. Nothing is saved until Send, so this doubles as "try before you buy".
5. After saving, a card shows the name, amount and category with Undo, for 6 seconds.
6. Tapping the card opens the 12 categories. The choice is remembered for that name.

### 5.4 Double tap on the Pixel

The app declares one static shortcut, `Speak`, which opens Home and starts listening.

Setup: Settings > System > Gestures > Quick Tap > Use Quick Tap > Open app > gear icon > Sisa > Speak. Android offers no API to set this for the user, so Settings shows these steps.

1. Double tap the back of the unlocked phone.
2. Home opens. A short vibration means "speak now".
3. Silence ends listening. The expense is saved and the water drops.

Rules:

1. Nothing is saved without recognized speech that contains an amount.
2. No speech for 5 seconds stops the microphone.
3. Touching the screen cancels listening.
4. The app never shows over the lock screen.
5. If Quick Tap fires by accident often, turn on "Require stronger taps".

If the shortcut cannot be selected on the device (tested in Milestone 0), add a second launcher entry named "Sisa Speak" and point Quick Tap at it.

### 5.5 Voice

| Item | Requirement |
|---|---|
| Engine | `SpeechRecognizer.createOnDeviceSpeechRecognizer`, wrapped behind one interface |
| Language | `id-ID`, checked with `checkRecognitionSupport` (Android 13+) |
| Model | If missing, call `triggerModelDownload`, then check support again |
| Hints | Pass the user's frequent names as `EXTRA_BIASING_STRINGS` |
| Results | Show partial text; from the top 3 results take the first with a valid amount |
| Privacy | The app stores no audio and sends no audio |

**When voice saves at once:** exactly one clear amount was recognized and it is Rp500,000 or less.

**Otherwise** the words go into the field, ready to fix and Send. The same happens for every voice entry when "Ask before saving voice" is on (off by default).

Fallback order if the Milestone 0 accuracy gate fails:

1. whisper.cpp on the phone, with voice activity detection in front of it.
2. Ship without in-app voice. Keyboard dictation into the field still works, because the same parser reads the line.

### 5.6 When voice does not work

The field is always next to the microphone, so no failure leads to a dead end and no error dialog is used.

| Situation | What happens |
|---|---|
| No speech or speech not recognized | Field shows "Didn't catch that". Retry or type |
| Two failures in a row | "Type it, or move somewhere quieter" |
| Words but no amount | Words go into the field, add the amount |
| Amount but no name | Saved as "Expense" without category |
| Unknown name | Saved without category, the card says so, tap to choose |
| Wrong amount or name | Undo, or edit in History |
| Ambiguous number ("dua lima") | Words go into the field with "Check amount" |
| Several items | One preview line per item, Send saves all |
| Microphone permission denied | Microphone shows a slash; tapping it asks again or opens settings |
| Indonesian voice not installed | "Download Indonesian voice" button |
| Recognizer busy or crashed | "Voice is not available right now", retry |
| Call or app switch while listening | Listening is cancelled, nothing saved |
| Offline | Everything still works; sync runs later |

### 5.7 Reading numbers and lines

| Input | Result |
|---|---|
| `kopi 29`, `kopi 29k`, `kopi 29rb`, `kopi 29.000`, `kopi 29,000` | Kopi, Rp29,000 |
| `kos 1,5jt`, `kos 1.5jt` | Kos, Rp1,500,000 |
| "kos satu juta lima ratus ribu" | Kos, Rp1,500,000 |
| "parkir goceng", "rokok ceban", "bensin gocap" | Rp5,000, Rp10,000, Rp50,000 |
| "es teh dua gelas sepuluh ribu" | Es teh dua gelas, Rp10,000 |
| "bensin 30, kemarin parkir 5" | Two entries, the second dated yesterday |
| "kopi 29 ribu sama roti 12 ribu" | Two entries |
| "nasi dan ayam 20 ribu" | One entry, Rp20,000 |

1. Amounts from 1 to 999 are read as thousands.
2. A dot or comma followed by exactly 3 digits is a thousands separator.
3. When there are several numbers in one item, the last one is the amount.
4. Split on `,`, "sama", "terus" or "dan" only when both sides have an amount.
5. Amounts above Rp500,000 are labelled "Check amount".

## 6. Screens

### 6.1 Navigation

Home is the only hub. The icon at the top opens Settings. The month card opens Month, a category or "All history" in Month opens History, a History row opens the edit sheet. Sign in appears once.

### 6.2 Home

```
 Thursday, 17 Dec                         (settings)

 +------------------------------------------------+
 |  Left today                      15 days left  |
 |  Rp28,000                                      |
 |  of Rp39,000 for today                         |
 |                                                |
 |~~~~~~~~~~~~~~~~~~~~ water ~~~~~~~~~~~~~~~~~~~~~|
 |################################################|
 +------------------------------------------------+
 +------------------------------------------------+
 |  Rp739,000 left this month                  >  |
 |  =========================---------            |
 |  Rp1,761,000 spent                             |
 |  - - - - - - - - -|- - - - - - - - - - -  39k  |
 |   |   |   |   |   |   |   .                    |
 |  Fri Sat Sun Mon Tue Wed Today                 |
 +------------------------------------------------+

 [ Type kopi 18                           ]  [mic]
```

| Block | Decision it supports |
|---|---|
| Tank | Buy it now or not |
| Left and spent this month | Slow down or not |
| 7 days against the limit | Is today unusual |
| Input bar | Log it now |

### 6.3 Screen list

Numbers match `sisa_screens.html`.

| # | Screen | What it shows |
|---|---|---|
| 1 | Sign in | Username, password, one button |
| 2 | Home | Tank, month card, input bar |
| 3 | Speaking | Live words in the field, stronger waves, Stop button |
| 4 | Saved | Card with category and Undo, water lower |
| 5 | Change category | 12 categories over a dimmed screen |
| 6 | Repeat | Field focused and empty, 3 chips, month card hidden |
| 7 | Try a price | Preview line, tank shows the result of buying |
| 8 | Over for today | Empty red tank, tomorrow's new limit |
| 9 | Voice not understood | "Didn't catch that" in the field |
| 10 | Empty days | Banner with "Nothing spent" and "Estimate" |
| 11 | Month | Total spent with one sentence about the biggest categories, every category; the label above the total picks months, a year or dates |
| 12 | History | By day or by name, search, Excel export, filter |
| 13 | Edit | Amount, name, category, date, Delete, Save |
| 14 | Settings | Cap, buffer, start day, fixed bills, voice, double tap, export, sign out |

### 6.4 Tank states

| State | Condition | Label | Line under the number | Color |
|---|---|---|---|---|
| Fine | 30% or more of today's limit left | Left today | of RpX for today | Mint |
| Low | Below 30% left | Running low | of RpX for today | Amber |
| Over | Below zero | Over today by | Tomorrow's limit drops to RpX | Red, no water |
| Over the month | Month left below zero | Over your monthly cap by | Nothing left for this month | Red, no water |
| Preview | Typing an amount | Left if you buy it / Buy it and you're over by | As above, or "This eats into your buffer" | By result |

### 6.5 Other states

| State | Screen shows |
|---|---|
| First run | Settings, to set the cap and fixed bills |
| No cap set | Spent today in the tank, "Set a monthly cap" |
| No entries yet | Full tank, empty chart, the input bar |
| Empty days exist | Banner above the month card |
| Offline or unsynced | "Not synced yet" in Settings, nothing blocked |
| Fixed bills exceed the cap | "Fixed bills are higher than your cap" |

## 7. Design system

### 7.1 Principles

1. One number, one chart, one input.
2. The water is the money left. Nothing else on screen is decorative.
3. Color means state: mint fine, amber low, red over.
4. Soft tinted surfaces with dark text. No large dark blocks on the light theme.
5. The same word, place and color for the same action everywhere.

The color scheme is fixed, not taken from the wallpaper. It follows system light and dark.

### 7.2 Color

| Role | Light | Dark |
|---|---|---|
| Screen | `#F4F7F6` | `#0E1413` |
| Card | `#FFFFFF` | `#1A2321` |
| Main text | `#14211E` | `#E6EFEC` |
| Secondary text | `#56655F` | `#A9B8B3` |
| Lines and tracks | `#DDE7E3` | `#2C3A36` |
| Primary button, selection | `#12604F` | `#5CCBA8` |
| Text on primary | `#FFFFFF` | `#06231C` |
| Past days bar | `#7A958D` | `#58706A` |
| Today bar, fine | `#12806A` | `#5CCBA8` |
| Today bar, low | `#A86E00` | `#E8B04A` |
| Over bar, delete | `#C8362A` | `#FF8A7C` |
| Saved card | `#17352E` | `#2A3D37` |
| Tank fine: background, water, text | `#E3F3EE`, `#ACE1CE`, `#0B3B31` | `#12302A`, `#1F5C4B`, `#E6EFEC` |
| Tank low: background, water, text | `#FDF2DA`, `#FFD98F`, `#4A3300` | `#2F2712`, `#6B5014`, `#FFF0CC` |
| Tank over: background, text | `#FBE7E3`, `#7A1F17` | `#3A1C18`, `#FFDAD5` |

The main light theme text pairs measure above 4.5:1 and chart bars at least 3:1 against their card.

Each category has a soft tile color and an icon. The exact values are in `sisa_screens.html`.

### 7.3 Type, shape, spacing, motion

| Item | Value |
|---|---|
| Numbers and titles | Bricolage Grotesque, bundled with the app |
| Everything else | Plus Jakarta Sans, bundled with the app |
| Hero number | 68 sp ExtraBold, tabular figures, down to 44 sp for long amounts |
| Body | 14 to 16 sp |
| Corners | Tank 36 dp, cards 32 dp, field and buttons 24 dp, chips 16 dp, sheet 32 dp |
| Spacing | 4 dp grid, 16 dp screen margin, 12 dp between cards |
| Elevation | Only the saved card, the category popup and the sheet |
| Water level | Spring with a small overshoot, about 800 ms |
| Waves | Two slow layers; taller while listening |
| Reduced motion | With "Remove animations" on, the water is still and levels jump |
| Haptics | Ready to speak, saved, voice failed |

### 7.4 Components in Compose

| Need | Component |
|---|---|
| Tank and waves | Custom `Canvas` |
| Charts | Custom `Canvas`, no chart library |
| Month progress | `LinearProgressIndicator` |
| Field | `BasicTextField` inside a surface |
| Microphone and Send | 64 dp filled icon button |
| Saved card | `Snackbar` with custom content |
| Categories popup | `Popup` with a flow layout |
| Edit | `ModalBottomSheet` |
| By day / By name, buffer | `SingleChoiceSegmentedButtonRow` |
| Ask before saving | `Switch` |

### 7.5 Charts

| Rule | 7 days | Where it went |
|---|---|---|
| Form | 7 columns, today last | Horizontal bars, every category with spending, largest first |
| Reference | Dashed line at today's limit | None |
| Color | Gray past days, state color today, red when over that day's limit | One color |
| Labels | Value on over days and today; tap a column for its value | Name left, amount right; tap a row for its entries |
| Outliers | Height capped at 2.5 times the limit, marked with a cut | None |

No legend, no pie, no second axis. Every mark has a screen reader label, and History gives the same data as a list.

### 7.6 Accessibility and copy

1. Touch targets 48 dp or more.
2. Font scale up to 200% without cut text; screens scroll when needed.
3. State is always written in words and has an icon, never color alone.
4. Copy is short and neutral. No scolding.
5. Money reads `Rp29,000`. Chips, chart labels and category totals shorten to `18k`, `Rp900k`, `Rp1.5M`. Amount fields show the separators while typing.

## 8. Money rules

### 8.1 Formulas

```
free       = monthly_cap - fixed_bills
buffer     = free * buffer_percent / 100
days_left  = days from today to the end of the month, inclusive
limit      = floor500(max(0, free - buffer - spent_before_today) / days_left)
left_today = limit - spent_today
left_month = free - spent_before_today - spent_today
tomorrow   = floor500(max(0, free - buffer - spent_before_today - spent_today) / (days_left - 1))
```

`floor500` rounds down to Rp500. `spent_*` excludes fixed bills, transfers, deleted rows and `excluded_from_stats`. On the last day of a month `tomorrow` is not shown. The month starts on day 1 unless changed in Settings.

The buffer defaults to 10% and can be 0, 10 or 20%. It is money the daily limit never hands out, so one bad day does not break the month.

### 8.2 Worked example

Cap Rp2,500,000, fixed bills Rp900,000, buffer 10%, spent before today Rp850,000, 17 December (15 days left), spent today Rp11,000.

| Number | Value |
|---|---|
| Free | Rp1,600,000 |
| Buffer | Rp160,000 |
| Limit today | Rp39,000 |
| Left today | Rp28,000 |
| Left this month | Rp739,000 |
| After a Rp250,000 purchase: over today by | Rp222,000 |
| After that purchase: limit tomorrow | Rp23,500 |

### 8.3 What counts as spending

| Event | Counted |
|---|---|
| Paid with cash, QRIS or debit | Yes |
| Paying a credit card bill | No, it is `transfer` |
| Cash withdrawal, e-wallet top up, moving money | No, it is `transfer` |
| Bank fees | Yes |
| Bill or installment for something bought before using the app | Yes, choose Bills |
| Imported rows marked `excluded_from_stats` | Kept in history, excluded from charts and limits |

### 8.4 Empty days

A day with no entry and not marked "Nothing spent" is empty. Because an empty day makes the limit look higher than it is, Home shows a banner.

1. "Nothing spent" marks the days as filled.
2. "Estimate" adds one entry per day, equal to the average of the last 14 filled days, rounded down to Rp500 and marked as an estimate. Single entries of 10% of the cap or more are left out of the average.

### 8.5 Spending report

```
spent = all counted entries of the period up to today, fixed bills included once charged
```

1. The period is one month, several months, a whole year, or a date range. It opens on the current month.
2. Months follow the budget start day, and are named after the month they start in. Each month ends the day before the next one starts, so a changed start day never hides a day or counts it twice.
3. Several months add up only the months picked, not the ones between them.
4. The sentence under the total names at most two categories. "No category" is a row in the list and never part of the sentence.
5. History totals use the same rule as `spent`, so a category row and the list it opens always agree.

### 8.6 Excel export

The Export button in History opens a sheet of options that starts from what History shows. Every option shows its value, and the number of entries and total update before the file is made.

| Option | Choices | Start value |
|---|---|---|
| Period | Months, whole year, dates, all time | From History |
| Categories | All, or any mix, "No category" included | From History |
| Name | Contains a text | From the search field |
| Amount | From, to, or both | Any |
| Include | Fixed bills; transfers and estimates | Everything |
| Extra sheets | By category, by month, by name | By category and by month |

1. The file always has Summary (total, counts and the options used) and Entries (one row per entry).
2. Dates are real dates and amounts are real numbers, so sorting, filters and formulas work.
3. Totals leave out transfers, estimates and excluded imports. Those rows stay in Entries with "No" under Counted.
4. Names are stored as text and can never run as formulas.

## 9. Categories

Twelve flat categories. Code in lowercase, label shown in the app.

| Code | Label | Examples |
|---|---|---|
| `meal` | Meals | nasi padang, geprek, bakso |
| `snack` | Snacks | gorengan, seblak, es krim |
| `coffee` | Coffee | kopi susu, latte |
| `groceries` | Groceries | beras, dada ayam, telur |
| `shopping` | Shopping | baju, charger, sepatu |
| `personal_care` | Personal care | skincare, potong rambut |
| `health` | Health | obat, dokter, gym |
| `transport` | Transport | bensin, parkir, gojek |
| `bills` | Bills | kos, listrik, pulsa |
| `subscription` | Subscriptions | Spotify, iCloud |
| `entertainment` | Entertainment | bioskop, game, camping |
| `transfer` | Transfer | tarik tunai, top up, pindah saldo |

Matching, in order:

1. Lowercase the name and turn punctuation into spaces. Match whole words.
2. Check the user's own rules, then the built-in dictionary.
3. The phrase with the most words wins. On a tie, the leftmost word wins ("nasi telur" is `meal`).
4. Otherwise leave it uncategorized. Do not guess.

When the user picks another category, save `name -> category` as a rule.

Seed data: `category_seed.csv` (1,300 keywords) and 19 personal rules in `expense_history.sql`. Words such as `tiket`, `sewa`, `cuci`, `paket` and `grab` are left out of the dictionary on purpose. The 327 test sentences pass, but they were written while tuning, so real accuracy must be measured in use.

## 10. Architecture

```
sisa/
  core/       Rust: money, parser, spoken numbers, categories, budget, storage, sync
  server/     Rust: Axum API, SQLite
  android/    Kotlin: Compose UI, speech, shortcut, permissions, Keystore
```

| Part | Choice |
|---|---|
| Rust to Kotlin | UniFFI, built with `cargo-ndk` |
| Phone storage | SQLite inside `core` |
| Server storage | SQLite in WAL mode, SQLx |
| HTTP from phone | Inside `core`, JSON over HTTPS |
| Passwords | Argon2id |
| Time zone | Asia/Jakarta |
| Deploy | GitHub Actions, GHCR, Docker Compose, Caddy |
| Web (later) | `core` compiled to WebAssembly; `sisa_screens.html` is a layout starting point |

UniFFI is used in production by Mozilla but is not yet at 1.0, so pin its version.

### API

| Endpoint | Purpose |
|---|---|
| `POST /auth/login` | Open a session |
| `POST /auth/logout` | Close it |
| `POST /sync` | Push local changes, pull changes after a cursor |
| `GET /export.csv` | Export |
| `GET /releases/latest` | Newest app version |
| `GET /health` | Health check |

Sync rules: rows have client-made UUIDs and `updated_at`, deletes are soft, the newest change wins, the server cursor is `server_seq`, and sending the same change twice is harmless. Recurring entries get an ID from rule and date, so they are never created twice.

## 11. Data model

Money is an integer in rupiah. Dates are local Jakarta dates.

| Table | Columns |
|---|---|
| `users` | id, username, password_hash, monthly_budget, period_start_day, buffer_percent, created_at |
| `sessions` | token_hash, user_id, expires_at, last_seen_at |
| `categories` | id (code), user_id, parent_id (unused), name (label), sort_order, is_hidden |
| `category_rules` | user_id, keyword, category_id, updated_at |
| `entries` | id, user_id, name, amount, category_id, spent_on, recurring_id, is_estimate, source, created_at, updated_at, deleted_at, excluded_from_stats |
| `recurring_rules` | id, user_id, name, amount, day_of_month, category_id, is_active, updated_at |
| `no_spend_days` | user_id, day, updated_at |
| `bank_transactions` | id, account, occurred_on, amount, name, raw_name, kind, category_id |
| `input_events` | phone only: at, source, outcome, duration_ms |

1. `source` is `text`, `voice`, `repeat`, `recurring`, `gap` or `import`.
2. An empty `category_id` means uncategorized.
3. The server adds `server_seq` to synced tables.
4. `input_events` is how the success metrics are measured.
5. "Ask before saving voice" is a phone setting and is not synced.

**Import order:** `expense_history.sql` creates some tables only if they are missing, and it lacks `users.buffer_percent` and `entries.updated_at`. Run the migrations first, give both columns defaults (10 and the current time), then load the file.

## 12. Security, privacy, distribution

1. Argon2id with at least 19 MiB, 2 iterations, parallelism 1. Five failed logins block for 15 minutes.
2. Random 256-bit session tokens, hashed on the server, valid 90 days and extended on use.
3. The token is encrypted with an Android Keystore key. Android backup is off for app data.
4. Every query filters by the session's user. Names and amounts never go to logs.
5. The history SQL and CSV exports hold financial data and names. Never commit them.
6. Nightly database backup stored outside the VPS, kept 30 days, restore tested before release.

**Install:** signed APK, installed directly or with ADB. Developer verification started in Indonesia on 30 September 2026 for participating app stores. Directly installed APKs are reported as not affected yet, with a global rollout planned for 2027, and ADB installs never need it. Register a free limited distribution account (up to 20 devices) early, and keep a copy of the signing keystore in a password manager.

## 13. Performance targets and risks

| Measure | Target |
|---|---|
| Double tap to ready to speak (cold start) | under 1.5 s |
| Home visible | under 1 s |
| Save to updated number | under 100 ms |
| End of speech to saved | under 1.5 s |
| Sync, 95th percentile | under 500 ms |
| Water animation | stops when the app is not visible |

These are targets, not measurements.

| Risk | Handling |
|---|---|
| On-device Indonesian is missing or weak | Milestone 0 gate, then the fallback order in 5.5 |
| Voice saves the wrong thing | Save rule in 5.5, Undo, edit, confirm setting |
| Shortcut not selectable in Quick Tap | Second launcher entry |
| Rust and Kotlin bridge takes too long | Time box of 2 days in Milestone 0, then decide again |
| Custom tank takes too long | Ship a flat level first, add waves later |
| App is never finished | Use it daily from the end of Milestone 1 |
| Number is wrong because data has holes | Empty day banner |
| Lost phone or VPS | Phone and server each hold a copy, plus off-site backup |

## 14. TODO per feature

### Milestone 0: prove the risks

Done when every item has an answer.

- [ ] Compose app on the Pixel calls a Rust function through UniFFI
- [ ] Check `id-ID` on-device support and download the model
- [ ] Say 30 real expenses, 10 in a noisy place; pass means 27 correct amounts
- [ ] Pick `Speak` under Quick Tap and time double tap to ready
- [ ] Decide the voice engine
- [ ] Register the package name and a limited distribution account

### Milestone 1: log and keep

Done when an expense typed on the phone is on the VPS, and Home matches section 8.2.

**F1 Login**
- [ ] `users` and `sessions` migrations
- [ ] Commands `admin create-user` and `admin reset-password`
- [ ] Sign in screen, sign out, rate limit, Keystore token
- [ ] Test: expired token rejected

**F11 Sync and server**
- [ ] Local store and `POST /sync` with cursor
- [ ] Test: offline entries arrive once after reconnecting
- [ ] Dockerfile, Compose, Caddy, `GET /health`
- [ ] CI: format, lint, test, image, signed APK
- [ ] Nightly off-site backup and one restore drill

**F12 History import**
- [ ] Migrations first, then load `expense_history.sql`
- [ ] Set the password with `admin reset-password`
- [ ] Check: 504 entries, Rp62,129,575 in total, 822 bank rows

**F2 Input bar (typing)**
- [ ] `core` money type and parser, tested with every row of 5.7
- [ ] Field, Send, saved card with 6 second Undo

**F5 Categories**
- [ ] Load `category_seed.csv` into `core`
- [ ] Matching rules of section 9 with tests
- [ ] Category popup and rule learning

**F7 Budget engine**
- [ ] Formulas of 8.1 in `core`, tested with 8.2 and the first and last day of a month
- [ ] Settings: cap, buffer, start day (including 29 to 31)
- [ ] Fixed bills: add, edit, pause; each is charged exactly once
- [ ] Editing this month leaves past months unchanged

### Milestone 2: lazy input

Done when an expense goes from double tap to saved in 5 seconds.

**F3 Voice**
- [ ] Recognizer behind one interface, partial results, biasing
- [ ] Spoken numbers, slang, several items
- [ ] Save rule and "Ask before saving voice"
- [ ] One test or manual check for every row of 5.6

**F4 Double tap**
- [ ] Static shortcut `Speak`
- [ ] Haptic when ready, 5 second silence stop, touch cancels
- [ ] Setup steps in Settings

**F13 Android app and release**
- [ ] Theme tokens of section 7, light and dark, bundled fonts
- [ ] Icon, version check, signed release

### Milestone 3: decide

Done when the four decisions in 6.2 can be made from the screens.

**F6 Home and Month**
- [ ] Tank with level, waves and the states of 6.4
- [ ] Reduced motion behaviour
- [ ] 7 day chart and month categories per 7.5
- [ ] Spending report per 8.5

**F8 Try before you buy**
- [ ] Preview while typing: tank, preview line, tomorrow's limit

**F9 History, edit, export**
- [ ] By day and by name, search, edit sheet, delete with Undo, CSV, Excel export per 8.6

### Milestone 4: extras

**F2 Repeat chips**
- [ ] Up to 3 frequent recent items, one tap to save

**F10 Empty days**
- [ ] Banner, "Nothing spent", "Estimate"

### Phase 2 (after 30 days of use)

- [ ] Web PWA
- [ ] Quick Settings tile and home screen widget showing the tank
- [ ] Lock screen shortcut, where the Android version allows app shortcuts
- [ ] Passkey or biometric lock

## Appendix A: devil's advocate, 6 rounds

| Round | Attack | Verdict | Change |
|---|---|---|---|
| 1. Scope | "This is too big. You will quit before using it." | Valid | Milestone 1 holds only what "left today" needs. Voice, charts and extras come after |
| 2. Stack | "All Rust is not faster to build or nicer to use." | Valid for the UI | Compose UI, Rust kept for logic and server |
| 3. Auto-save | "It will save background talk or a misheard price." | Valid | One recognized amount up to Rp500,000, otherwise the field; Undo; confirm setting; success metric |
| 4. Voice | "In a noisy warung it fails, then what?" | Valid | The field sits next to the microphone, a defined response for each failure, accuracy gate |
| 5. Design | "The water is decoration and will get annoying." | Partly valid | The level and color carry the value, the number is always text, motion stops off screen and with "Remove animations" |
| 6. Trust and survival | "The number lies, then the data or the app disappears." | Valid | Transfer rules, buffer, empty day banner, backups, keystore copy, developer verification |

What stays open and only real use can answer: Indonesian recognition accuracy on this phone, and whether logging is still happening after 30 days.

## Appendix B: sources

1. Abandonment of self-tracking: https://www.smunson.com/portfolio/projects/lifelogs/life_after_tracking_chi16.pdf
2. Speech against keyboard for text entry: https://arxiv.org/abs/1608.07323
3. Speech for numeric entry: https://apps.dtic.mil/sti/pdfs/ADA402966.pdf
4. How people hold phones: https://www.uxmatters.com/mt/archives/2013/02/how-do-users-really-hold-mobile-devices.php
5. Progressive disclosure: https://www.nngroup.com/articles/progressive-disclosure/
6. Visual hierarchy: https://www.nngroup.com/articles/visual-hierarchy-ux-definition/
7. Graphical perception: https://vis.arc.vt.edu/%7Enpolys/projects/safas/science.pdf
8. Glanceable visualizations: https://www.microsoft.com/en-us/research/uploads/prod/2018/08/GlanceableVis-InfoVis2018.pdf
9. Material 3 Expressive research: https://design.google/library/expressive-material-design-google-research
10. Confirmation and undo: https://www.nngroup.com/articles/confirmation-dialog/
11. Pixel gestures: https://support.google.com/pixelphone/answer/7443425
12. Quick Tap and app shortcuts: https://www.androidauthority.com/pixel-shortcut-quick-tap-3076667/
13. Touch target size: https://support.google.com/accessibility/android/answer/7101858
14. SpeechRecognizer: https://developer.android.com/reference/android/speech/SpeechRecognizer
15. Whisper on silence: https://amical.ai/blog/whisper-hallucination
16. UniFFI: https://github.com/mozilla/uniffi-rs
17. Developer verification: https://support.google.com/android-developer-console/answer/16561738
18. Direct APK and ADB installs: https://code2native.com/blog/android-developer-verification-explained
