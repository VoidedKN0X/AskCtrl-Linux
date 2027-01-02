# Changelog

What changed in each release of AskCtrl for Linux, newest first. Every release on the [Releases page](https://github.com/VoidedKN0X/AskCtrl-Linux/releases) has the same notes, with the download and its SHA-256.

This file follows the release list in the app's AppStream metadata (`data/com.vknxworks.AskCtrl.metainfo.xml`), which is what GNOME Software shows.

## v1.0.31 (2027-01-02)

**Fixed**

- With the phone on its side, the keyboard open and a file added, the message box stays in the window
- With the phone on its side and the keyboard open there is only a low strip left for the app. The field you type in now stays in sight there in more cases, also with very large text
- A file of the app that is read at the very moment it is saved for the first time no longer counts as damaged
- A newer library for the connection with the phone's keyring, where the app keeps its keys

Tested on a PC with the phone's system and a made-up service: a chat with a picture, found again after a restart, a key saved; 400 starts with and without a PIN. On a Fairphone 6: the update from 1.0.30 with a PIN, the chats kept, a wrong and the right PIN, five starts while locked. Not tried: the real services.

## v1.0.30 (2026-12-31)

**Screen readers no longer end the app.** When a page with a link in an answer was closed while a screen reader was on, AskCtrl could end by itself a moment later: GTK entered such a link twice, and the second entry pointed nowhere once the page was gone. It is entered once now. Nothing changes when no screen reader is used.

Seen on a PC with the phone's system and a made-up AI server, with a test program that reads the pages the way a screen reader does: 1.0.29 ended at the second page, this version went through 34 pages. There too: every page in German and French on a screen of 360 points, and the pages at rest. On a Fairphone 6: the update from 1.0.29 with a PIN, a wrong and the right PIN, five starts. Not tried: a real screen reader on the phone, a real server, and a reader whose very first question to the app is what's under the finger, on a link; that may still go wrong.

## v1.0.29 (2026-12-31)

**Fixed: Settings after a restore.** After restoring a backup, the page went on showing the old choices until it was opened again; now it shows the restored ones at once.

**Fixed: a rare crash.** AskCtrl could, rarely, close by itself while a window to save a file closed.

Checked on a PC with the phone's system and a made-up AI server: a backup saved, cancelled and replaced, and restored, with the page the same as after a restart; every page in German and French on a screen of 360 points; the pages at rest. On a Fairphone 6: updated from the last version with a PIN, a wrong and the right PIN, five starts. Not tried: a file window on the phone itself.

## v1.0.28 (2026-12-30)

**Fixed: "Forgot PIN?" asks the keyring first.** When the keyring's password question was closed or not answered, your chats and keys could already be deleted although the app lock stayed on. Now nothing is erased until the keyring is open.

Tested on a Fairphone 6: updating over 1.0.27 with an app PIN, a wrong and a right PIN, and five starts from the lock page. "Forgot PIN?" with the keyring's question closed, unanswered and answered late was tested on a PC with the phone's system. Not tried: turning the phone itself and a real finger on the screen.

## v1.0.27 (2026-12-30)

**Fixed: "Try again" under an answer** asks the keyring for its password once more, also when you had closed the question before. It used to fail again without asking.

**Fixed: the app no longer stands still** for up to 15 seconds when you open a chat while the keyring is locked: your API keys are read at the start, together with your chats.

Tested on a Fairphone 6 (postmarketOS with Phosh): updating over 1.0.26 with an app PIN set, a wrong and the right PIN, five starts from the lock page, and large text. On a PC with the same system: 200 starts, 100 of them locked, and the keyring services gnome-keyring and oo7. The 15 second standstill was seen on that PC, and it is gone there. The closed question followed by "Try again" was played with a build of the same code without the early reading of the API keys, once with the password typed only after 25 seconds. Not tried: turning the phone itself, and a real finger on the screen.

## v1.0.26 (2026-12-30)

**Fixed: attaching a file in German at the largest text.** With the phone's text at its largest, the menu under the plus button didn't open in German, so no file could be attached. Now it opens. In another menu the beginning of a long line was off the screen; it's whole now.

**Large text:** the hints in empty fields get smaller instead of being cut off, a chat's name takes up to three lines in the list, the model's name fits beside the chat's title, and the instructions of a project have more room. Some hints are shorter, with their explanation in the line under the field.

**Phone on its side:** the "New chat" button no longer covers the first chat.

**Also:** a long chat title goes on in a second line, and the pages speak of the phone's keyring without naming a program.

Tested on a Fairphone 6: updating over 1.0.25 with an app PIN, a wrong and a right PIN, five starts from the lock page, and large text. The rest was seen in the same system on a PC, with a made-up server; the start was repeated 200 times there. Turning the phone itself and a finger on the screen were not tried.

## v1.0.25 (2026-12-30)

**Fixed: a keyring that answers late.** If your phone's keyring still waits for its password when you type your PIN, the lock page now says "Waiting for the keyring" and AskCtrl opens by itself as soon as the password is given. Before, it gave up and you had to type the PIN again.

**Long titles:** a chat's title in the list goes on in a second line instead of being cut. At very large text, with the phone on its side, more of the model's name is shown beside the title of a chat.

Tested on a Fairphone 6: updating over 1.0.24 with an app PIN, a wrong and a right PIN, five starts from the lock page, and large text. The rest was seen in the same system on a PC, with a made-up server; the start was repeated 200 times there. Turning the phone itself and a finger on the screen were not tried.

## v1.0.24 (2026-12-30)

**Better:** On the app lock's page a wrong PIN is now always told in sight, also with the phone on its side and the page scrolled down. During the wait after five wrong tries the page stays where you scrolled it, so "Forgot PIN?" can be reached. When "Forgot PIN?" isn't confirmed, the page says that nothing was deleted.

At large text the title of a chat takes two lines beside the name of its model, and long page titles go on in a second or third line instead of being cut. In German your device is called "Smartphone" everywhere.

JPEG XL pictures are now refused whatever the file is called: a damaged one could keep the system's picture reader busy for ever.

Tested on a Fairphone 6: updating over 1.0.23 with a saved chat and an app PIN, unlocking by touch and with typed digits, and a new answer from a made-up server. The rest was seen in the same system on a PC. Turning the phone itself and a finger on the screen were not tried.

## v1.0.23 (2026-12-29)

**Fixed: an answer scrolls when your finger starts on a text with a link in it.** A swipe that began on such a paragraph did nothing before. A tap still opens the link, once; links in the first line of a table now open the same way as the others. Tested on a PC with the phone's system, a finger on its screen and made-up chats: swiping from a link, beside it, in a table and in a block of code, also while the answer is still coming in; tapping a link in a heading, a paragraph, a list and a table; the mouse and the keyboard; every page upright, on its side and in large text; and 100 starts in a row. On a Fairphone 6: the update from 1.0.22 with a PIN and a chat from before, a new answer, opening a link with the pointer, lock and unlock. Not tried: a real API key, and a real finger on the phone.

## v1.0.22 (2026-12-29)

**Fixed: the message field stays in sight when the phone is on its side and the keyboard is open.** The search and "About you" do the same, and the PIN page can be scrolled there. A chat's menu can be scrolled to its last line on a low screen, and the page for usage shows its whole text when nothing is counted yet. Tested on a PC with the phone's system, with made-up chats: every page upright and on its side, also in large text, a message of 24 lines, the wrong and the right PIN, and 100 starts in a row. On a Fairphone 6: the update from 1.0.21 with a PIN and a chat from before, new answers, lock and unlock. Not tried: a real API key, a real finger, and turning the phone itself.

## v1.0.21 (2026-12-28)

**Fixed: the field you type in keeps its size after you turned the phone.** Turned sideways and back, a long question had too little or too much room. The field also stays in sight when the phone is on its side and the keyboard is open. The app lock's PIN is kept more carefully: when the phone's storage is full or its keyring doesn't take a new PIN, AskCtrl says so and your old PIN keeps working, and your PIN, API keys and chats stay when the phone's keyring service, gnome-keyring, is replaced by its successor oo7. A rare case in which the app wouldn't have opened is gone; it was found in another Ctrl app and never seen in AskCtrl. Tested on a PC with the phone's system and a made-up server: all of this, a full storage, "Forgot PIN?" and 100 starts in a row. On a Fairphone 6: the update from 1.0.20 with a PIN and a chat from before. Not tried: a real API key, a real finger, and turning the phone itself.

## v1.0.20 (2026-12-27)

**Fixed:** A photo taken with the phone turned now goes to the model upright; before, it was sent lying on its side. When a file in a chat can't be opened any more, AskCtrl says so and names it; before, it was left out without a word. If the file belongs to the message you are sending, nothing is sent. If it belongs to an earlier message, the chat goes on without it and the model is told which file is missing. When only the phone's keyring doesn't answer, AskCtrl says that the files are still there and that you can try again (checked with automatic tests only). The small pictures of your attachments keep one size; before, one photo could fill a third of the chat. When you have tapped something low in the list of chats, the list stays there when it is drawn again (tried on the PC, in a test copy that draws it again every 8 seconds instead of every 10 minutes). Tried with a stand-in server on a PC with the phone's system and on a Fairphone 6: turned photos and a removed file. A damaged file was tried on the PC, the update from 1.0.19 with a PIN and a chat on the phone. A real provider was not tried.

## v1.0.19 (2026-12-27)

**Changed:** AskCtrl now uses plain http only for this phone and your home network. Before, it also sent your API key and your messages unencrypted to an http address on the internet. If you saved such an address, nothing is sent to it any more and AskCtrl says why: open the server in Settings and change it to https, or to its address at home. The address and the key are kept. **Fixed:** an export replaces an older file only when the new one is complete. The menu of a chat or project stays open, and a tap on one counts, while the list changes. If the app locks while you change your PIN or turn the lock off, that ends and nothing is changed behind it; when you leave Settings during the question for your finger, the reader is given back. At large text buttons and long messages fit the screen. A project's instructions, name and chosen model are saved when you leave its page at once, and two messages opened for editing no longer mix up. "Test the connection" says what the server answered, also when no model is set. Up to 20 files fit on a message, in a row you can scroll. An image that is damaged or has too many pixels is refused with a sentence; it could take all of the phone's memory. Tried on a PC with the phone's system, with made-up accounts and a stand-in server and fingerprint reader, in English, Dutch, German and French, and on a Fairphone 6 (update from 1.0.18 with a PIN, chats, edited messages, attachments, a project, the connection test and an http address on the internet); a real finger and real servers were not tried.

## v1.0.18 (2026-12-26)

**Fixed:** A photo or file you add to a message and then leave without sending is deleted now. Until now it stayed on the phone, encrypted; those earlier versions left behind go after you unlock AskCtrl. If one of your chats can't be read, nothing is deleted. Turning on "Unlock with fingerprint" asks for your PIN first (tried with a stand-in reader, not with a real finger). Leaving the page that asks for your PIN while it is being checked no longer turns the lock off, and if AskCtrl locks while the lock is being turned off, the lock stays on. Tried on a Fairphone 6 and on a PC with the phone's system, with made-up chats and files.

## v1.0.17 (2026-12-26)

**Fixed:** AskCtrl now says so when something can't be saved, for example because the phone's storage is full. When a chat can't be deleted it stays in the list and AskCtrl says that not everything could be deleted; before, it said "Deleted" although files were still there. A server or a project that can't be taken off the list stays as it is, with its API key. A chat that another program asks AskCtrl to open while it is locked now waits until you unlock it, and only the last one asked for opens. Seen on the phone: the messages for a setting, for unpinning a chat and for deleting a chat, and the update from 1.0.16 with a PIN. Removing a server or a project that can't be saved was not tried on the phone.

## v1.0.16 (2026-12-25)

**Fixed:** "Delete all chats" also deleted your projects when the phone's keyring didn't answer at that moment. Projects now stay, and in that state no backup is made and nothing is restored over them; the app says why. The Projects page says when projects can't be read, instead of showing none. A damaged settings or lock file is kept under another name and you are told once; the app lock stays on. The keys of the PIN page no longer move when a message appears.

**New:** haptic feedback in the same places as the Android version. It follows the phone's own feedback setting.

Tested on a Fairphone 6 with made-up chats: silent keyring, damaged files, and updating from 1.0.15 with a PIN set. Not tested: a real provider account. The haptics were checked without anyone feeling them on the phone.

## v1.0.15 (2026-12-25)

The app lock covers open sheets, menus and questions too, and after unlocking you are back where you were.

## v1.0.14 (2026-12-24)

With the app lock on "As soon as you leave", opening a menu no longer locks AskCtrl. Leaving the app still does. The time away now also counts while the phone sleeps.

## v1.0.13 (2026-12-24)

A long chat opens at its newest message. Tapping the tick beside the empty API key field no longer removes the saved key, and "Remove the key" is only shown when there is one. The titles in the chat list are easier to read.

## v1.0.12 (2026-12-24)

when this phone's keyring is slow or doesn't answer, AskCtrl says so, waits for it and shows your chats by itself. Nothing is replaced or written unencrypted because of that, and your API keys stay.
Fixed: a PIN that couldn't be checked no longer counts as a wrong one, and the app says so.
Fixed: turning the app lock off can no longer leave a lock that no PIN opens.
Fixed: the wait after wrong PINs goes on while the app is closed, and doesn't start again.

## v1.0.11 (2026-12-23)

"Forgot PIN?" now erases everything AskCtrl keeps on this phone (chats, projects, API keys, usage counts, settings) and says exactly what goes, as on Android; cut off halfway, it finishes at the next start.

## v1.0.10 (2026-12-23)

"Forgot PIN?" now deletes your chats and projects first and takes the app lock off last. If AskCtrl is closed halfway, it finishes the reset the next time it opens. It asks twice before it starts. Your settings and API keys stay, as before.

## v1.0.9 (2026-12-22)

**New:** close AskCtrl halfway an answer and it finishes that answer in the background, saves it and tells you with a notification (without any of its text). Tap it to open the chat.

## v1.0.8 (2026-12-22)

If the keyring does not answer at start, the app no longer makes a new key in place of the one your saved data is sealed with; it waits and tries again next time.

## v1.0.7 (2026-12-22)

Tapping the tab you are already on scrolls its list back to the top.

## v1.0.6 (2026-12-21)

**New:** With CameraCtrl installed, the + menu in a chat has Take a photo: the photo goes straight into your message and is not saved anywhere else. Messages now sit above the tab bar and the New chat button instead of on top of them.

## v1.0.5 (2026-12-16)

The app lock is harder to get around: the PIN is also tied to a secret in the phone's keyring, the lock stays on when its settings file is removed, the app locks when the phone's screen locks, and Forgot PIN asks for the phone's password first.

## v1.0.4 (2026-12-16)

Privacy and polish: data the app keeps (history, recents, saved forecasts and similar) is now encrypted at rest with a key in your keyring; GalleryCtrl no longer leaves thumbnails of vaulted or deleted photos behind; lower idle CPU in SkyCtrl; layout fixes found in the final review.

## v1.0.3 (2026-12-16)

Final review on a real phone: layout and text fixes (labels no longer cut off, in all four languages), lower idle CPU use where found, and screenshots for GNOME Software. Details in the commits.

## v1.0.2 (2026-12-15)

The floating tab bar sits lower: 12 px above the bottom edge instead of higher up, with lists, mini player, buttons and toasts moved along.

## v1.0.1 (2026-12-15)

Full review: memory leaks fixed, lower idle battery use, smoother scrolling with the Android blur, text grows with the system text size, no keyboard popping up on page open, a "Run in the background" switch where the app can run in the background, translations and dates in your language, and many smaller look and stability fixes.

## v1.0.0 (2026-12-14)

First release.
