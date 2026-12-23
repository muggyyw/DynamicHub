# Adding a widget

A widget is described by data and drawn by functions; it has no life of its own.

1. **Describe** it in `crates/core/src/widgets.rs`: add a `WidgetId` and one line in
   `WIDGETS` with its key, icon, default activity priority (0 = never shows an activity),
   update kind, requirement, whether it has a panel, and whether it starts enabled.
   Anything that reads private content must start disabled.
2. **Name** it in `strings.txt`: `widget.<key>` and `widget.<key>.desc`, in both languages.
   A test fails if either is missing. The name is also the accessible name.
3. **Store** its data in `Model` (`crates/app/src/model.rs`), with an `Event` for news and
   a `Cmd` for actions.
4. **Integrate** in its own module: `start(bus) -> sender`. The thread must block on its
   channel or on Windows events, and end on a stop message.
5. **Wire** it in `App::apply` (start when enabled, stop and clear when disabled) and
   `App::sync` (when does it post an activity?).
6. **Draw** in `panels.rs`: `size`, `compact`, `expanded` and its panel.

| Lifecycle | Where |
|---|---|
| initialise / destroy | `App::apply` starts and stops the integration with the setting |
| update | `Event` → `App::event` → `Model` → redraw |
| visible / hidden | `HubState::Panel(id)`; `Update::WhileVisible` widgets sample only then |
| failure | a panic while drawing is caught and the panel closes; an integration that fails reports itself unavailable |

## Third-party widgets

There is deliberately no plug-in loading in this version: foreign code inside the process
could read the clipboard history and everything the user allowed the hub to read. The
intended design is a separate process per plug-in that sends *data*, never code:

```json
{ "api": 1, "id": "vendor.build", "name": {"en": "Build", "tr": "Derleme"},
  "activity": { "icon": "wrench", "title": "Compiling", "progress": 0.42, "priority": 50 },
  "actions": [ { "id": "cancel", "label": {"en": "Cancel", "tr": "İptal"} } ] }
```

It maps onto the existing types (`Activity`, `Event`, `Cmd`), would travel over a named
pipe restricted to the current user, and would need the user's approval per plug-in.
