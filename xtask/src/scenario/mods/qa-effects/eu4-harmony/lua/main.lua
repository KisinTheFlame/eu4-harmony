local france = { country = "FRA" }
local frame, origin, ticks

local function add(game, name, n)
  local state = game.script.variable(france, name)
  game.script.set_variable(france, name, (state.set and state.value or 0) + n)
end

return {
  on_session = function()
    frame, origin, ticks = 0, nil, 0
  end,
  on_frame = function()
    frame = frame + 1
  end,
  effects = {
    qa_begin = function(game, value)
      assert(frame == 0)
      add(game, "qa_started", value)
    end,
    qa_digit = function(game, digit)
      local prior = game.script.variable(france, "qa_sequence")
      game.script.set_variable(france, "qa_sequence", (prior.set and prior.value or 0) * 10 + digit)
      if digit == 1 then
        origin = frame
        assert(game.script.fire_event(france, "qaeffects.2"))
      elseif digit == 5 then
        assert(frame > origin)
        add(game, "qa_deferred", 1)
      end
    end,
    qa_grant = {
      scope = "country",
      args = {
        amount = "integer",
        who = { type = "country", default = "ROOT" },
        notify = { type = "boolean", default = false },
        kind = { type = "enum", values = { "gold", "silver" }, default = "gold" },
        extra = { type = "block", optional = true, fields = { level = { type = "integer", default = 2 } } },
        ports = { type = "list", items = "province", optional = true },
      },
      tooltip = { key = "QA_EFFECT_PREVIEW", values = { AMOUNT = "amount", WHO = "who" } },
      run = function(game, args, scope)
        assert(args.who == "FRA" and scope.country == "FRA")
        assert(args.notify and args.kind == "gold" and args.extra.level == 2 and args.ports[1] == 183)
        add(game, "qa_granted", args.amount)
      end,
    },
    qa_country = {
      args = "country",
      run = function(game, target)
        add(game, "qa_valid", target == "FRA" and 1 or 100)
      end,
    },
    qa_tick = function(game, digit)
      assert(digit == 1)
      ticks = ticks + 1
      if ticks == 4096 then
        game.script.set_variable(france, "qa_ticks", ticks)
      end
    end,
  },
}
