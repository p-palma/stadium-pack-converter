# Stadium Pack Converter

A small app for the **Kojuro skin** for Football Manager 27. It turns a stadium picture pack into the
format the skin's club page reads, so every club shows its own ground.

Downloads (one file each, nothing to install):

- **Windows:** [stadium-pack-converter.exe](https://github.com/p-palma/stadium-pack-converter/releases/latest/download/stadium-pack-converter.exe)
- **Linux** (FM27 through Steam's Proton): [stadium-pack-converter-linux](https://github.com/p-palma/stadium-pack-converter/releases/latest/download/stadium-pack-converter-linux)
- **Mac:** [stadium-pack-converter-mac.zip](https://github.com/p-palma/stadium-pack-converter/releases/latest/download/stadium-pack-converter-mac.zip)
  (the Kojuro skin itself isn't made for Mac yet: this app is ready for when it is)

Get the skin: https://ko-fi.com/s/2817643952

## How to use it (with FM closed)

1. Download a stadium picture pack and unzip it anywhere. For example sortitoutsi's
   [Stadium Backgrounds](https://sortitoutsi.net/graphics/style/17/sortitoutsi-backgrounds-megapack) or the free
   [Mini Stadiums Superpack](https://www.fmscout.com/a-mini-stadiums-superpack-fm24.html) by stevemc.
2. Open the app.
   - Windows: if it shows "Windows protected your PC", click **More info > Run anyway**.
   - Mac: the first time, right-click the app and choose **Open**, or allow it in
     **System Settings > Privacy & Security**.
   - Linux: make the file executable (`chmod +x stadium-pack-converter-linux`) and run it.

   The app is free and not signed, so the system doesn't know it yet.
3. **Your stadium pack folder**: click *Choose...* and pick the pack's folder.
4. **Save to** is already filled in with FM27's `graphics/Stadium Pack` folder. Keep it:
   - Windows: `Documents\Sports Interactive\Football Manager 27\graphics\Stadium Pack`
   - Mac: `~/Library/Application Support/Sports Interactive/Football Manager 27/graphics/Stadium Pack`
   - Linux: the same folder inside FM27's Proton prefix (`steamapps/compatdata/4530370/pfx/drive_c/users/steamuser/Documents/...`)
5. Click **Convert Stadium Pack**. After a few seconds it shows how many clubs have a photo.
6. Start FM27 and open a club page.

Using several packs? Put them in one folder and choose that folder. Added or removed a pack? Run it again.
To remove the photos, delete `graphics/Stadium Pack`.

## What it does

- Reads every `config.xml` in the folder you choose (packs inside packs too) and takes each
  `pictures/club/<id>/stadium` line (`team/<id>` only as a fallback). Folders named *stadium* with
  loose `<club id>.jpg` files and no config work too.
- Packs that name photos after the **stadium** (`pictures/stadium/<id>/stadium` or `/background`,
  like sortitoutsi's) work as well: a table from FM27's database says which clubs play at each
  stadium, so every club that plays there gets the photo (both clubs of a shared ground). A club's
  own photo wins, and a photo from inside the ground wins over one from outside.
- The id always comes from the pack's `config.xml`; the photo files can have any name. Upper and
  lower case don't matter, on any system.
- Copies each photo once into the Save to folder (`stadium_<club id>.<ext>`) and writes one
  `config.xml` for the skin. The first pack in the list wins a club.
- A sortitoutsi "Latest Changes" pack holds only the new photos: unzip it over the complete pack
  (sortitoutsi's own advice), or add both folders with the changes first, so the newer photos win.
- It only reads your packs and never changes them. It writes only into the Save to folder,
  needs no admin rights and no internet.

## Build it yourself

Rust (https://rustup.rs), then in this folder:

```
cargo run --release --bin make-stadium-table -- "<FM27 folder>"
cargo build --release
```

The first line makes `stadium-clubs.txt` from your own FM27 install (it only reads the game's database, in about
2 seconds); the build embeds it. Without it the app still converts packs named by club id. Make the table again
after an FM update that changes the database. The app is in `target/release/`.

`cargo test --release` runs the tests. Test mode without the window:
`stadium-pack-converter --source <pack folder> [--source <another>] --out <folder> [--report <file>] [--table <stadium-clubs.txt>]`

GitHub Actions (`.github/workflows/build.yml`) builds and tests it on Windows, Linux and Mac; a `v*` tag makes a
draft release with the three downloads.

Version 1.0 was a Windows-only C# app (`StadiumPackConverter.cs`, `build.bat`); 2.0 is the same converter in Rust,
checked to write the same files from the same packs.

## Licence

MIT (see `LICENSE`). Stadium photos from packs belong to their authors: please credit them.
Free and unofficial, by twitch.tv/kojuropp.
