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

1. Download any FM stadium picture pack and unzip it anywhere. Packs made for older FM versions work too.
2. Open the app.
   - Windows: if it shows "Windows protected your PC", click **More info > Run anyway**.
   - Mac: the first time, right-click the app and choose **Open**, or allow it in
     **System Settings > Privacy & Security**.
   - Linux: make the file executable (`chmod +x stadium-pack-converter-linux`) and run it.

   The app is free and not signed, so the system doesn't know it yet.
3. **Stadium packs**: drop the pack's folder on the window, or click *Choose folder…* and pick it. Pasting a
   folder's path (Ctrl+V) adds it too.
4. **Save to** shows *Stadium Pack, in FM27's graphics folder*. Keep it:
   - Windows: `Documents\Sports Interactive\Football Manager 27\graphics\Stadium Pack`
   - Mac: `~/Library/Application Support/Sports Interactive/Football Manager 27/graphics/Stadium Pack`
   - Linux: the same folder inside FM27's Proton prefix (`steamapps/compatdata/4530370/pfx/drive_c/users/steamuser/Documents/...`)

   *Change…* saves it somewhere else (then copy the folder into FM27's `graphics` folder). A folder that already
   holds other files gets a `Stadium Pack` folder inside it.
5. Click **Convert Stadium Pack**. The button fills up as it works; after a few seconds the app shows how many clubs
   have a photo, and *Open the folder* shows the result.
6. Start FM27 (restart it if it was open) and open a club page.

Using several packs? Add them all (*Add pack…*, or drop them on the window): the first in the list wins a ground
two packs share, and × takes one off the list. Added or removed a pack? Convert again: it replaces the folder it
made before, also one made by version 1.0. To remove the photos, delete `graphics/Stadium Pack`.

## What it does

- Reads every `config.xml` in the folders you choose (packs inside packs too) and takes each
  `pictures/club/<id>/stadium` line (`team/<id>` only as a fallback). Folders named *stadium* with
  loose `<club id>.jpg` files and no config work too.
- Packs that name photos after the **stadium** (`pictures/stadium/<id>/stadium` or `/background`,
  like sortitoutsi's) work as well: a table from FM27's database says which clubs play at each
  stadium, so every club that plays there gets the photo (both clubs of a shared ground, women's and
  B teams too). A club's own photo wins, and a photo from inside the ground wins over one from outside.
- Packs that name each photo by stadium, club and team id at once (FM Scout's Mini Stadiums) use all
  three: the club gets its photo, and the other clubs at that ground get it through the stadium id.
  Club and team lines ending in `/background` aren't read (a club background can be any picture);
  a pack's stadium lines reach those clubs.
- A club that moved ground since the pack was made (an older pack) gets the pack's photo of its FM27
  ground when the pack has one, since the club page shows that ground's name.
- The id always comes from the pack's `config.xml`; the photo files can have any name. Upper and
  lower case don't matter, on any system.
- Copies each photo once into the Save to folder (`stadium_<club id>.<ext>`) and writes one
  `config.xml` for the skin. The first pack in the list wins a club.
- A sortitoutsi "Latest Changes" pack holds only the new photos: unzip it over the complete pack
  (sortitoutsi's own advice), or add both folders with the changes first, so the newer photos win.
- It only reads your packs and never changes them. It writes only into the Save to folder,
  needs no admin rights and no internet.

## Packs it was tested with

Checked on 16 Dec 2026 with FM27's database; the counts are the clubs that get a photo.

| Pack | How it names photos | Clubs |
|---|---|---|
| sortitoutsi Stadium Backgrounds Megapack 2026.12 | stadium id | 30,609 |
| sortitoutsi Stadium Backgrounds 2026.12 Latest Changes (alone) | stadium id | 242 |
| FM Scout Mini Stadiums Superpack 2024, by stevemc | stadium, club and team id | 9,173 |
| FM Scout FM 2024 Backgrounds – Stadiums Pack, by stevemc | stadium, club and team id (`/background`; the stadium ids are used) | 8,699 |

sortitoutsi's complete pack was also checked in FM27: the club pages showed the right grounds. FM Scout's packs are
made for FM24; with Mini Stadiums, 156 clubs that moved ground since then get their FM27 ground. Converting several
packs together reaches more clubs: sortitoutsi plus Mini Stadiums gives 30,930.

## Licence

MIT (see `LICENSE`). Stadium photos from packs belong to their authors: please credit them.
Free and unofficial, by twitch.tv/kojuropp.
