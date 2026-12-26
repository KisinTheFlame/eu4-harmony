# Script


**Reading** (`pdx_core`):

- `0x170cd10` reads a file whole.
- A reader (`0x1709570`, vtable `0x1dbf7d0`) takes statements, key, operator and value, from a tokenizer: text (`0x1dbf958`, next token `0x170e700`) or binary (`0x1dbf988`).
- Keys are token ids: every key, trigger, effect and modifier name the game knows is in the token table. A name it does not know becomes an id made at run time.
- The tokenizer initializer at `0x170d250` loads fixed records before dynamic names are added. At `0x170d2a3` it takes the first id at `0x1fd8660`, the first name at `0x1fd8664` and the exclusive end at `0x2324620`. The stride at `0x170d2d9` is 520 bytes. The 6648 records include non-effect keywords.
- Directory enumeration at `0x19f6d40` takes a PhysFS directory name and returns a null-terminated list of names or null on failure. The directory reader at `0x1716dd0` walks that list and releases the original pointer through `0x19f6f60` (PhysFS free list).
- `0x1709280(writer, id)` writes a key in either format.

**Persistent objects** (`persistent.cpp`) share one vtable layout. Commands, the world, effects, triggers, scopes and the application all use it.

| Slot | What |
| --- | --- |
| `+0x08` | Write as a block (`0xd2f410`) |
| `+0x10` | Write the fields |
| `+0x18` | Read (`0x17068b0`), calling `+0x20` for each key |
| `+0x20` | Read one key |
| `+0x30` | Fix up after reading |
| `+0x38` | Report an error with file and line |

**Triggers.**

- `0xb8ba90(out, token)` makes one by its token, a switch of 899 cases.
- When the switch has nothing, `0xb89f60` tries idea groups, religions, trade goods, institutions, areas and scripted triggers.
- A trigger's evaluate is `+0x30` and its tooltip `+0x48` (vtable of `is_rival`: `0x1cf7d10`, [countries.md](../countries/countries.md)).

**Effects.**

- `0x5dec50(container, reader, token)`, also the effect block's `+0x20`, makes one of about 617 kinds (counted by the objects it allocates).
- Execute is `+0x78`, the tooltip's key `+0x68`.
- Every effect is listed at `[0x233fe48]` and checked at the end of InitGame.

The [effect factory](scripts.md#how-an-effect-is-found) falls back to a
name lookup at `0x5e4b04`. RSI holds the reader, RDI the container and R14D
the original token. The temporary string at RSP+0x30 survives the scripted
effect lookup and the last two scope lookups. Only a miss reaches the
"Unknown effect type" diagnostic at `0x5e4ecd`.

The scalar path at `0x5e4b6e` appends the node from RAX to the container's
vector at +0x10. It passes reader+0x440 to method +0x48. The common tail
at `0x5e4efb` destroys the temporary key and calls `0x5ef140` to store the
token at node+0x28 when a node was created. A block instead goes through
method +0x18 with the reader itself.

One scalar class (`0x5e7690`, vtable `0x1c9c588`) calls the base constructor
at `0x5de770` and initializes a string at +0x38. Its reader at `0x5ddce0`
copies the NUL-terminated value from token+4. Its deleting destructor at
`0x5de3b0` destroys the string, calls the base destructor at `0x5de8d0`
and frees 0x58 bytes when asked. The base owns child nodes and removes
itself from the validation list under the effect mutex.

The base effect (`0x1c9e548`) executes its children in vector order at
`0x5ed800`, calling +0x78 once per child with the current scope in RDX
and forwarding R8D. Its +0x68 method at `0x43eaf0` returns an empty
tooltip string. The meaning of the forwarded integer remains unknown.

**The rest of the script engine.**

- **Scopes.** A scope is a persistent object of 0xd0 bytes (`0x1c38158`): the province `+0x28`, the country `+0x2c`.
- **Modifier types** are built into the code (`0x8d84a0`, records of 0x60 bytes at `0x2358080`); `static_modifiers` and the like give them values.
- **Scripted triggers and effects.** Scripted triggers, effects and functions are databases of their own. Parameterized script is compiled per use (`metascript.cpp`, `0xdb0990`; inferred from its log lines).
- **Scripted GUI.** It binds `common\custom_gui` to `.gui` elements by name (`scriptable_gui.cpp`).

**Localisation.**

- `pdx_localize` parses the `.yml` files and keeps the hash table.
- `localize.cpp` loads `localisation\languages.yml`, then `localisation\**\*.yml`, then `localisation\replace`. The table is `[0x2357b20]`.
- The lookup `0x14b34a0` fills in `$NAME$`. Where `[Root.GetName]` is evaluated was not found.
- How the framework changes this: [unicode-text.md](../interface/unicode-text.md).

**Saves.** One reader and one writer serve text and binary, and a zip holds the parts ([saves.md](../program/saves.md)). The world's writer `0x74ff30` writes the game state.
