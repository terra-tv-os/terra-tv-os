# Making apps for Terra TV OS

An app source is a **public GitHub repo with a `terra.json` file**. People press **+** in the Store, type
`yourname/yourrepo`, and your apps appear. Nobody has to approve them.

## A website as an app

Put this in `terra.json` at the top of the repo. That is the whole app:

```json
{
  "name": "My apps",
  "apps": [
    {
      "id": "io.github.yourname.radio",
      "name": "Radio",
      "summary": "Stations from everywhere",
      "type": "web",
      "url": "https://radio.example",
      "color": "#224466"
    }
  ]
}
```

It opens full screen in its own Firefox profile, with its own sign-ins and with uBlock Origin. Arrow keys move between
links and buttons. If you make the site yourself, use real `<a>` and `<button>` elements and big text, and the remote
just works. A page that handles arrow keys itself should be shown as playing video or use
its own native app, because Terra handles them first.

## A native app

Native apps are [Flatpaks](https://docs.flatpak.org), so they can be written in anything and run in a sandbox.
Start from the [app template](https://github.com/terra-tv-os/app-template): press **Use this template**, change the
code, push a tag such as `v1.0.0`, and GitHub builds and publishes it.

```json
{
  "id": "io.github.yourname.MyApp",
  "name": "My App",
  "type": "native",
  "asset": "myapp.flatpak"
}
```

- `asset` is the exact name of a file attached to your **latest GitHub release** (not a pre-release).
- `id` must be the app ID inside the Flatpak. Terra refuses the file otherwise.
- Build for `x86_64` with a runtime from Flathub.

To try a build on a TV without publishing it, copy the file there and run `flatpak install --user myapp.flatpak`.

**Updates:** publish a release with a new tag. Terra looks once a day. If the new version asks for more permissions,
people have to approve it in the Store first, so ask for few and add them rarely.

### Making it feel right on a TV

- Start full screen. Text of 24 px or more; people sit three metres away.
- Everything must work with **arrows, Enter and Esc**. Show clearly what is selected.
- Do not use the Home key: it always closes the app. Save as you go; you get a normal quit signal.
- Expect 2 GB of memory and a weak graphics chip.
- **Games:** gamepads normally act as arrow keys. Set `"gamepad": true` to read the gamepad yourself, and add
  `--device=input` to the Flatpak's `finish-args`. The Guide button still goes home.

## An app that is already on Flathub

You can list it next to your own:

```json
{ "id": "org.videolan.VLC", "name": "VLC", "type": "flathub" }
```

## All fields

| Field | For | Meaning |
|---|---|---|
| `id` | all, required | Unique, with at least one dot. Letters, digits, `-` and `_`. Never change it later |
| `name` | all, required | Shown on the tile |
| `type` | all, required | `web`, `native` or `flathub` |
| `url` | web, required | Must start with `https://` |
| `asset` | native, required | The `.flatpak` file in the latest release |
| `summary` | all | One short line |
| `color` | all | Tile colour, `#rrggbb` |
| `icon` | all | `https://` address of a PNG, JPG or SVG, up to 2 MB |
| `category` | all | Row on the home screen: `Watch`, `Listen`, `Social`, `Games`, `Apps`, or your own |
| `user_agent` | web | Pretend to be another browser, for sites that insist |
| `adblock` | web | `false` starts the app without ad blocking. The user can change it |
| `gamepad` | native, flathub | `true` if the app reads the gamepad itself |

One mistake makes Terra reject the whole file and say why, so test with **+** before telling people.

## Several repos

Give each repo the GitHub topic **`terra-app`** (the cog next to *About* on the repo page). Adding just `yourname` or
your org then finds all of them, including ones you make later.

## What Terra checks, and what it does not

Terra checks that a native app is the exact file GitHub has for the release and that it has the promised ID, and it
shows the permissions it wants. An app from one source can never replace an app from another. Terra does **not** check
what an app does. People are told that before installing.
