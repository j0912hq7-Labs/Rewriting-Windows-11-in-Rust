# RustWindows11 release notes · 29716.1001 SV09

[中文](CHANGES.md) · **English** · [한국어](CHANGES.ko.md)

December 23, 2026. What is different from SV08, how it was tested, and what is still open.

[Ten big problems](#ten) · [26 fixes](#fixes) · [Known limits](#limits) · [How it was tested](#tests)

<a id="ten"></a>

## Ten big problems

Nine passed testing. The last one is half done: the expiry date cannot be removed.

1. **The About page was hidden** The page and its 18 search entries are back. The expiry date, November 1, 2027, is still there. It comes from the certificate Microsoft used to sign these preview builds and has nothing to do with licence, key or activation. We neither changed nor hid it.
2. **“This PC → Properties” did not open the classic System page** The desktop, file windows, Start menu, Win+Pause and Control Panel all open it now. The first time after a restart takes about 10 seconds.
3. **Answer files led to a blue screen or a broken setup** We could not reproduce the blue screen. We only removed its possible triggers: no whole-system compression, no commands during setup, and two answer files that each cover their own part. Five new virtual machines installed with no error message, blue screen or restart loop.
4. **“Open with” for pictures kept going back to Paint** Windows itself now records your choice. We switched .jpg to another program, and it stayed that way after restarting the desktop, signing out and a cold start.
5. **Files could not be copied to a phone, and `mtp://` failed** You can copy, move, rename and delete in both directions. When a file is replaced, the new one is written in full before the old one is deleted. This was tested with a virtual Android phone, never a real one.
6. **Turning on WSL failed with 0x800F0950** The server component with the missing package is gone. WSL and Virtual Machine Platform can be turned on offline in Windows Features. Only turning them on was tested. No Linux distribution was installed.
7. **Bluetooth, Wi-Fi, network and volume panels** A left click opens the original system panels, and the right-click menus are there. The Wi-Fi list no longer asks for permission in English, and the camera switches and services are back, though no real camera was connected. Bluetooth was tested with a virtual adapter. No real Wi-Fi card has been tested.
8. **The Win key alone did not open Start** It now uses a keyboard hook. After a cold start and without touching the mouse, Win opens Start, Win closes it, and typing searches.
9. **Red errors in the event log** The luafv 7000 error at every start is gone, and so are two CommonLog errors at first start. One SAM 12302 entry still appears at first start, with no visible effect.
10. **Acceptance from scratch with the final ISO** Disc, USB drive, image only, BIOS and a third-party answer file: all five new virtual machines went straight to the desktop.

<a id="fixes"></a>

## 26 fixes

1. **The desktop comes back** After its process was killed, SV08 stayed black until you signed out. Now it recovers in about a second, and other windows are not affected.
2. **Startup switches work** Apps you turn off in Task Manager stay off, and the Startup folder works.
3. **sfc no longer replaces the desktop** After `sfc /scannow` and a restart, the shell and Task Manager are unchanged. The price is that sfc always reports files it cannot repair.
4. **Taskbar settings open** “Taskbar and Navigation” in Control Panel responds.
5. **Licence terms open** The link on the classic System page now shows the Chinese text for this build.
6. **Other programs can use the taskbar** Buttons show progress, small windows can remove their button, and programs that ask to stay off the taskbar no longer fail.
7. **Tray icons respond to a left click** Left, double and right clicks send the same messages as in Windows. This was checked with our own tray program, not with a Qt program.
8. **Task Manager knows the new desktop** Actions such as “Restart Explorer” work.
9. **Window switching you can see** Alt+Tab and Win+Tab both show a window list with live pictures.
10. **More shortcuts** Win+number, Win+Home, Win+T, Win+B, Win+Shift+S and Win+period are connected.
11. **Drag and drop** Files drag to the desktop. Desktop icons drag into file windows, programs and the Recycle Bin.
12. **Pasting over an existing name** Windows shows the progress and asks whether to replace, skip or keep both. Files copied from phones, mail attachments and archive programs can be pasted on the desktop too.
13. **Right-click menu** The letter keys in brackets work, raw words such as edit and print are gone, and “Extract All” responds. Archive programs that only handled the first file are fixed too, but that part has only a unit test.
14. **Media keys** Volume, mute, play and calculator keys are connected.
15. **Window details** Windows with higher rights can be minimised from the taskbar, the input indicator responds to clicks, and ending one Store app no longer closes them all.
16. **Phones** “Open device to view files” goes straight to the phone. If the cable is pulled during a copy, it names the file that may be incomplete. If the phone is locked, it asks you to unlock it.
17. **Recycle Bin** One damaged record no longer blocks the page or emptying it.
18. **Dead network shortcuts** A desktop shortcut to a computer that is off no longer freezes the whole desktop.
19. **Locked BitLocker drives** They are shown as locked and can be unlocked from the page or the right-click menu.
20. **When to show notifications** Programs that ask Windows whether they may show one now get a true answer.
21. **Typing and sorting** The address bar accepts names such as “此电脑” (This PC). Chinese folders in the sidebar sort by pinyin. You can paste into Start search and cancel delete prompts with Esc.
22. **The recovery environment starts** SV08 stopped at 0xC0000487. Now “Choose an option” appears after about 30 seconds. Run `reagentc /boottore` as administrator and restart to get there.
23. **`\\wsl.localhost`** The service it needs is back. No distribution was installed to test it.
24. **A cleaner image** Leftover files and records from the build process are gone.
25. **File window fixes from Arke 0.14.2** The Recycle Bin page stays current, “Show in folder” selects the file, “Replace all” works when a phone reports no dates, and folders with saved web pages can be copied. The fixes for extended attributes and USB progress have only unit tests.
26. **The black window at first sign-in** It is gone.

In addition, 1,291 upstream commits were merged into Arke and 302 into Argus. The results for each upstream issue are in [UPSTREAM.md](source/UPSTREAM.md#en).

<a id="limits"></a>

## Known limits

### Setup and start

1. My own PC is the only physical machine I’ve used it on so far. It still needs extensive testing across more PC models and hardware. Physical phones, Wi-Fi cards, dedicated graphics cards, real cameras, work or school accounts, dual boot, and USB tools such as Rufus and Ventoy were not tested.
2. A PC that has revoked Microsoft’s 2011 boot certificate will refuse to start this disc until you turn off Secure Boot in the firmware. We had no such PC to test.
3. Setup has no Intel VMD driver. If your SSD is missing from the disk list, choose “加载驱动程序” (Load driver) or turn off VMD in the BIOS.
4. Do not use SV08 answer files with SV09. If your own answer file sets `ProtectYourPC` to 3, remove that line. It turns off location for the whole PC, and the Wi-Fi list may then show no networks.
5. Starting the disc in BIOS mode was only taken as far as the disk page. Full graphical installs were done in UEFI mode.

### Expiry, activation and updates

1. We cannot promise what happens after the expiry date. With the clock moved past November 2027, a virtual machine still reached the desktop and showed one extra “about to expire” notice. Online use, physical PCs and longer periods were not tried. Please replace it before then.
2. Offline it is not activated. Whether it activates depends on the licence of that PC.
3. Automatic updates are off. Installing system updates has not been tested. A cumulative update may fail, or may bring back Microsoft’s shell. Back up first.
4. sfc results no longer tell you whether the system is damaged. Do not use `DISM /RestoreHealth` or a repair install.

### Off by default

1. There is no built-in antivirus. Defender is not in the image. Third-party antivirus programs have not been tried.
2. 40 Settings pages are hidden, mainly Windows Update, Windows Security, Recovery, Troubleshoot, the Insider Program and the AI features.
3. These services stay disabled, as in SV08: sharing folders with other PCs, incoming Remote Desktop, scanners, fingerprint and face sign-in, smart cards, network discovery, WPS, shadow copies, search indexing, EFS, WebDAV, Hyper-V integration services and telephony. To turn one on, run `sc config <service> start= demand` as administrator and restart. They were not tried one by one.
4. USB drives do not open AutoPlay. Win+V does nothing because clipboard history is off.
5. Crash dumps, error reports and the page file are off. No dump file does not mean there was no crash.
6. .NET 3.5 has no install source. You need the NetFx3 files for the same build.

### Desktop and files

1. The window list appears only on the first screen. The notification centre covers the clock. Press Esc to close it.
2. When you search Start for English text in Chinese input mode, the first Enter confirms the text and the second one opens the result.
3. Win+period opens Character Map, not the emoji panel.
4. The taskbar has no thumbnail buttons, docked toolbars, notification sounds or focus mode yet.
5. Copying or moving files on the desktop has no Undo. Icons have no shortcut arrow and cannot be dragged with the right button.
6. After you change a default program, open file windows show the new icon only when reopened.
7. With a dead network shortcut on the desktop, desktop files appear about 20 seconds late after a start. No files are lost.
8. Files copied from a phone get the time of the copy as their date. On phones that do not allow renaming, a file with the same name cannot be replaced directly, and the old one is kept.
9. Opening Settings for the first time after a start takes about 20 seconds.
10. The Xbox app installs Gaming Services, which kept crashing and restarting in a virtual machine. Uninstalling it solves this.
11. In tests of an earlier build, the desktop window manager crashed once and recovered. It has not happened with the final image.

<a id="tests"></a>

## How it was tested

1. Five new virtual machines were installed from the final ISO. In our test setup, counted from the click on Next, the USB install took 6 min 41 s to the desktop. The disc install took 14 minutes while another machine was installing too.
2. 98 classic entries and 166 Settings addresses were opened one by one, with no crash and no blank window. 40 Settings addresses stayed on the previous page or were aliases, and 6 classic entries opened no window.
3. The full lists for shortcuts, files, phones, the Recycle Bin and Task Manager were run on the previous build. On the final image we repeated the changed parts and the ten big problems.
4. Arke: 6,121 tests passed and 2 failed. Those 2 failed before our changes as well. Argus: 2,669 passed, 0 failed. Checks that were skipped or did not pass are listed in [BUILD.md](source/BUILD.md#en).
5. We carried out the four steps before going online. After a restart the system asks for the password, no longer signs in by itself, has the firewall and UAC on, and logs no new errors.
6. We installed a first browser: winget installed Firefox 162.0.2 and Microsoft Store installed Opera. The Get button for Firefox in the Store was greyed out at the time. We did not look into why.
