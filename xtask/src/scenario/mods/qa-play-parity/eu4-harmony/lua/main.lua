local shown = false
local last_count = -1

local function words(text)
  return { text = text }
end

local function refresh_count(game, force)
  if not shown then
    return
  end
  local ok, armies = pcall(game.army.list)
  if not ok or type(armies) ~= "table" then
    return
  end
  local land = 0
  for _, unit in ipairs(armies) do
    if unit.kind == "army" then
      land = land + 1
    end
  end
  if force or land ~= last_count then
    last_count = land
    game.window.army_sync.count.text = words("Land armies: " .. tostring(land))
  end
end

return {
  windows = {
    army_sync = {
      size = { 280, 140 },
      title = words("Army sync"),
      panel = false,
      anchor = "top_left",
      offset = { 560, 260 },
      items = {
        { type = "text", name = "count", at = { 20, 20 }, size = { 240, 40 }, text = words("Land armies: 0") },
      },
    },
  },
  on_session = function()
    shown = false
    last_count = -1
  end,
  on_session_ended = function()
    shown = false
    last_count = -1
  end,
  on_frame = function(game)
    refresh_count(game, false)
  end,
  on_button = function(game, name)
    if name == "unit_sync_button" then
      if shown then
        shown = false
        game.window.close("army_sync")
      else
        shown = true
        game.window.open("army_sync")
        refresh_count(game, true)
      end
    end
  end,
  on_window = function(_, name, open)
    if name == "army_sync" and not open then
      shown = false
    end
  end,
}
