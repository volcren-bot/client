--!strict
local Host = require("@volcren/host")
local game_state = Host.game_state
type ClientState = Host.ClientState
local GameState = require("@volcren/game_state")
local Log = require("@volcren/log")
local LoginWorldSwitcher = require("@volcren/login_world_switcher")
local Mouse = require("@volcren/mouse")
local RecommendSurvey = require("@volcren/recommend_survey")
local TitleScreen = require("@volcren/titlescreen")
local Toplevel = require("@volcren/toplevel")
local WelcomeScreen = require("@volcren/welcome_screen")

local Login = {}

local NEXT: { [number]: string } = {
	[TitleScreen.WELCOME] = "sign_in_with_steam",
	[TitleScreen.PLAY_NOW] = "play_now",
	[TitleScreen.DISCONNECTED] = "try_again",
	[TitleScreen.ERROR] = "try_again",
	[TitleScreen.INVALID_CREDENTIALS] = "try_again",
	[TitleScreen.CONNECTION_ERROR] = "try_again",
}

function Login.login(): boolean
	local state = game_state()
	if state.game_state == nil then
		Log.log("Login", "game state unknown")
		return false
	end
	if state.game_state ~= GameState.LOGIN_SCREEN and state.game_state ~= GameState.LOGIN_SCREEN_AUTHENTICATOR then
		return false
	end
	local layout = state.login
	if layout == nil then
		Log.log("Login", "login screen layout unknown (agent didn't find it, or is older than protocol 7)")
		return false
	end

	local name: string? = NEXT[layout.screen]
	local button = if name then TitleScreen.button(layout, name) else nil
	if button == nil then
		return false
	end
	Mouse.click(button)
	return true
end

local POLL_MS = 250
local PRESS_MS = 1000
local SURVEY_TIMEOUT_MS = 2000

local function in_game(state: ClientState): boolean
	local root = state.root_interface
	return state.game_state == GameState.LOGGED_IN and root ~= nil and Toplevel.LAYOUT[root] ~= nil
end

local function leave_disabled_world()
	local current = LoginWorldSwitcher.current()
	local choices = Host.world_choices()
	if
		current == nil
		or choices == nil
		or choices.played
		or #choices.on == 0
		or current == LoginWorldSwitcher.picked()
		or table.find(choices.on, current)
	then
		return
	end
	Log.log("Login", `world {current} is off in Account Settings, picking another`)
	if not LoginWorldSwitcher.switch_random() then
		Log.warn("Login", `couldn't pick another world, logging in to world {current}`)
		LoginWorldSwitcher.close()
	end
end

function Login.sign_in(timeout_ms: number?): boolean
	local limit = timeout_ms or 60000
	local elapsed = 0
	local world_checked = false

	local function wait(ms: number): boolean
		Host.sleep(ms)
		elapsed += ms
		return elapsed < limit
	end

	while true do
		local state = game_state()
		if in_game(state) then
			break
		end
		local layout = state.login
		if layout ~= nil and layout.screen == TitleScreen.INVALID_CREDENTIALS then
			Log.log("Login", "invalid credentials")
			return false
		end
		if
			not world_checked
			and layout ~= nil
			and (layout.screen == TitleScreen.WELCOME or layout.screen == TitleScreen.PLAY_NOW)
		then
			world_checked = true
			leave_disabled_world()
		end
		local pressed = Login.login() or WelcomeScreen.play()
		if not wait(if pressed then PRESS_MS else POLL_MS) then
			Log.log(
				"Login",
				if WelcomeScreen.is_open(game_state()) then "timed out on the lobby" else "timed out logging in"
			)
			return false
		end
	end

	local survey_waited = 0
	while survey_waited <= SURVEY_TIMEOUT_MS do
		if RecommendSurvey.is_open() then
			RecommendSurvey.skip()
			return true
		end
		if not wait(POLL_MS) then
			break
		end
		survey_waited += POLL_MS
	end
	return true
end

return Login
