import { invoke, isTauri } from '@tauri-apps/api/core';
import { applyTodoAction, parseTodos, type TodoAction, type TodoSnapshot } from './todo-model';
export const todoStorageKey = 'jstools:todo-preview';
export async function listTodos(): Promise<TodoSnapshot> { if(isTauri()) return invoke('todo_list'); return parseTodos(localStorage.getItem(todoStorageKey)); }
export async function mutateTodo(action: TodoAction): Promise<TodoSnapshot> { if(isTauri()) return invoke('todo_mutate',{action}); const mutate=async()=>{const next=applyTodoAction(parseTodos(localStorage.getItem(todoStorageKey)),action); localStorage.setItem(todoStorageKey,JSON.stringify(next)); window.dispatchEvent(new Event('jstools:todos-changed')); return next;}; return navigator.locks ? navigator.locks.request('jstools:todo-preview',mutate) : mutate(); }
