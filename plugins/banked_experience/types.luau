--!strict

export type Stack = { id: number, count: number }

export type Needs = {
	stacks: { Stack }?,
	crushed: { number }?,
	doses: { number }?,
	degrime: number?,
}

export type Activity = {
	key: string,
	name: string,
	level: number,
	xp: number,
	random: boolean?,
	needs: string?,
	output: Stack?,
}

export type Item = {
	key: string,
	skill: string,
	ids: { number },
	by_dose: boolean?,
	activities: { Activity },
}

export type Piece = { key: string, name: string, bonus: number }

export type Modifier = {
	key: string,
	name: string,
	skill: string,
	xp: number?,
	save: number?,
	pieces: { Piece }?,
	set_bonus: number?,
	save_each: number?,
	only: { [string]: boolean }?,
	except: { [string]: boolean }?,
	group: string?,
}

return {}
