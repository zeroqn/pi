/**
 * The plain JSON Schema for `todowrite`, shared by the native pi tool and the tool-bridge
 * publication. A hand-written schema keeps this package free of a runtime schema dependency.
 */
export const TODO_STATUSES = ["pending", "in_progress", "completed", "cancelled"] as const;
export const TODO_PRIORITIES = ["high", "medium", "low"] as const;

export const TODO_PARAMETERS = {
	type: "object",
	properties: {
		todos: {
			type: "array",
			description:
				"Replace the current task list with this complete set of todos. Include every task you intend to track this turn — pending, in_progress, completed, or cancelled — because the list overwrites previous state.",
			items: {
				type: "object",
				properties: {
					content: { type: "string", description: "Brief description of the task" },
					status: { type: "string", enum: [...TODO_STATUSES] },
					priority: { type: "string", enum: [...TODO_PRIORITIES] },
					id: { type: "string", description: "Optional stable id for the todo" },
				},
				required: ["content", "status"],
			},
		},
	},
	required: ["todos"],
	additionalProperties: false,
} as const;
