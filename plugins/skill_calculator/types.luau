--!strict

export type Action = {
	key: string,
	name: string?,
	item: number?,
	sprite: number?,
	level: number,
	xp: number,
	method: string?,
}

export type Skill = {
	name: string,
	sprite: number,
	goal: number,
	actions: { Action },
}

export type Bonus = {
	key: string,
	name: string,
	skill: string,
	value: number,
	conflicts: { string }?,
	only: { string }?,
	except: { string }?,
	methods: { string }?,
}

return {}
