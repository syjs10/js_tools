<script setup lang="ts">
import { computed, ref } from "vue";
const props = defineProps<{ root: any; selected?: string; colors: string[] }>();
const emit = defineEmits<{
  select: [id: string];
  task: [id: string, done: boolean];
}>();
const query = ref("");
const collapsed = ref(new Set<string>());
const rows = computed(() => {
  const result: {
    id: string;
    text: string;
    depth: number;
    color: string;
    children: boolean;
    done: boolean;
  }[] = [];
  const walk = (node: any, depth: number, color: string) => {
    if (!node?.data) return;
    const id = node.data.uid;
    result.push({
      id,
      text: node.data.text ?? "",
      depth,
      color,
      children: !!node.children?.length,
      done: !!node.data.jstoolsDone,
    });
    if (!collapsed.value.has(id) || query.value)
      for (const [index, child] of (node.children ?? []).entries())
        walk(
          child,
          depth + 1,
          depth === 0 ? props.colors[index % props.colors.length]! : color,
        );
  };
  walk(props.root, 0, "#888b9a");
  return result.filter(
    (row) =>
      !query.value ||
      row.text.toLowerCase().includes(query.value.toLowerCase()),
  );
});
function toggle(id: string) {
  const next = new Set(collapsed.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  collapsed.value = next;
}
</script>
<template>
  <aside class="mindmap-outline">
    <header><span>☷</span><strong>大纲</strong><small>Outline</small></header>
    <input v-model="query" aria-label="搜索脑图主题" placeholder="搜索主题…" />
    <div class="outline-tree">
      <article
        v-for="row in rows"
        :key="row.id"
        :class="{
          selected: selected === row.id,
          done: row.done,
          root: row.depth === 0,
        }"
        :style="{ '--branch-color': row.color, '--depth': row.depth }"
      >
        <button
          v-if="row.children"
          class="collapse"
          :aria-label="(collapsed.has(row.id) ? '展开' : '折叠') + row.text"
          @click="toggle(row.id)"
        >
          {{ collapsed.has(row.id) ? "›" : "⌄" }}</button
        ><span v-else class="dot">•</span
        ><button class="text" @click="emit('select', row.id)">
          {{ row.text }}</button
        ><button
          class="task"
          role="checkbox"
          :aria-checked="row.done"
          :aria-label="'完成主题 ' + row.text"
          @click="emit('task', row.id, !row.done)"
        >
          {{ row.done ? "✓" : "" }}
        </button>
      </article>
    </div>
    <footer>点击主题定位 · 点击圆圈标记完成</footer>
  </aside>
</template>
<style scoped>
.mindmap-outline {
  width: 215px;
  flex: none;
  display: flex;
  flex-direction: column;
  padding: 12px;
  background: #fafafe;
  border-right: 1px solid #dddfe8;
  color: #626775;
  gap: 10px;
}
header {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  padding: 2px 4px 8px;
}
header span {
  color: #7465d4;
  font-size: 18px;
}
header small {
  font-size: 10px;
  color: #9193a0;
  margin-left: auto;
}
.mindmap-outline input {
  border: 1px solid #e1e2ec;
  border-radius: 8px;
  background: white;
  padding: 8px;
  font-size: 11px;
  box-sizing: border-box;
  min-width: 0;
  width: 100%;
}
.outline-tree {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
article {
  display: flex;
  align-items: center;
  min-height: 37px;
  gap: 5px;
  padding-left: calc(var(--depth) * 12px);
  border-radius: 6px;
  position: relative;
}
article:not(.root):before {
  content: "";
  position: absolute;
  left: calc(var(--depth) * 12px + 7px);
  top: 0;
  bottom: 0;
  width: 1px;
  background: var(--branch-color);
  opacity: 0.4;
}
.outline-tree button {
  border: 0;
  background: none;
  padding: 4px;
  cursor: pointer;
  color: inherit;
  font-size: 11px;
}
.collapse,
.dot {
  flex: none;
  width: 16px;
  text-align: center;
  color: var(--branch-color) !important;
  z-index: 1;
  background: #fafafe !important;
}
.text {
  flex: 1;
  min-width: 0;
  text-align: left;
  overflow-wrap: anywhere;
  line-height: 1.5;
}
.root .text {
  font-weight: 650;
  font-size: 13px;
}
.task {
  flex: none;
  height: 15px;
  width: 15px;
  border: 1.5px solid var(--branch-color) !important;
  border-radius: 50% !important;
  padding: 0 !important;
  color: var(--branch-color) !important;
  line-height: 12px;
}
.done .task {
  background: var(--branch-color);
  color: white !important;
}
.done .text {
  text-decoration: line-through;
  color: #9b9eaa;
}
.selected {
  background: #ebe8f8;
}
.mindmap-outline footer {
  font-size: 9px;
  color: #979aa8;
  padding: 6px 2px;
}
@media (max-width: 700px) {
  .mindmap-outline {
    width: 160px;
    padding: 8px;
  }
}
</style>
