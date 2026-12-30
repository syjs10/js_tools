import assert from 'node:assert/strict';
import { test } from 'node:test';
import { applyTodoAction, filterTodos, parseTodos, validTodoDate } from '../src/todo-model.ts';
import { mergeMemes, memeSearchError } from '../src/meme-model.ts';
import { tools } from '../src/tools.ts';
import { parseToolDocument } from '../src/tool-document.ts';
import { defaultSettings, validateSettings } from '../src/settings-model.ts';
const empty = () => ({items:[],revision:0,error:null});
test('todo CRUD keeps original data and rejects stale edits after another window toggles', () => {
 const created=applyTodoAction(empty(),{type:'create',title:' 测试待办 ',priority:'high',dueDate:'2028-02-29'},10,'one');
 assert.equal(created.items[0].title,'测试待办');
 const toggled=applyTodoAction(created,{type:'toggle',id:'one',done:true},11);
 assert.equal(created.items[0].done,false);assert.equal(toggled.items[0].done,true);
 assert.throws(()=>applyTodoAction(toggled,{type:'update',id:'one',title:'old',priority:'normal',dueDate:null,expectedUpdatedAt:10},12),/其他窗口/);
 const updated=applyTodoAction(toggled,{type:'update',id:'one',title:'new',priority:'low',dueDate:null,expectedUpdatedAt:11},12);
 assert.equal(updated.items[0].title,'new');assert.equal(updated.items[0].done,true);
 assert.equal(applyTodoAction(updated,{type:'clear-completed'},13).items.length,0);
 assert.equal(applyTodoAction(updated,{type:'delete',id:'one'},13).items.length,0);
 assert.throws(()=>applyTodoAction(empty(),{type:'toggle',id:'missing',done:true}),/删除/);
 assert.deepEqual(parseTodos(JSON.stringify(updated)),updated);
});
test('todo filters combine text and state, sort priority and date, and validate stored data', () => {
 let value=applyTodoAction(empty(),{type:'create',title:'Work later',priority:'low',dueDate:null},1,'low');
 value=applyTodoAction(value,{type:'create',title:'Work now',priority:'high',dueDate:'2026-12-31'},2,'high');
 assert.deepEqual(filterTodos(value.items,'WORK','active').map(i=>i.id),['high','low']);
 assert.deepEqual(filterTodos(value.items,'later','all').map(i=>i.id),['low']);
 assert.equal(filterTodos(value.items,'','completed').length,0);
 for(const date of ['2026-02-29','2026-13-01','0000-01-01','../file']) assert.equal(validTodoDate(date),false);
 assert.equal(validTodoDate('2028-02-29'),true);
 assert.throws(()=>applyTodoAction(empty(),{type:'create',title:' ',priority:'normal',dueDate:null}),/内容/);
 assert.throws(()=>parseTodos('{broken'));
 const duplicate={...value,items:[value.items[0],value.items[0]]};assert.throws(()=>parseTodos(JSON.stringify(duplicate)),/格式/);
});
test('meme pages deduplicate by media URL and both tools support independent windows and settings', () => {
 const one={id:'1',url:'https://img.doutupk.com/a.gif',title:'hi',pageUrl:'https://www.doutula.com/photo/1',provider:'doutula',animated:true};
 assert.equal(mergeMemes([one],[one,{...one,id:'2',url:'https://img.soutula.com/b.jpg'}]).length,2);
 assert.equal(memeSearchError('开心'),null);assert.ok(memeSearchError(' '));
 for(const id of ['meme','todo']) {assert.ok(tools.some(t=>t.id===id));assert.deepEqual(parseToolDocument({tool:id,text:'draft',state:{query:'猫'}}),{tool:id,text:'draft',state:{query:'猫'}});}
 const settings=defaultSettings();settings.plugins.meme={provider:'fabiaoqing',pasteMode:'image'};assert.equal(validateSettings(settings),null);settings.plugins.meme.provider='unknown';assert.match(validateSettings(settings),/表情包/);
});
