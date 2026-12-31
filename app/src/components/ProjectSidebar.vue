<script setup lang="ts">
import type { ProjectSummary } from "../project-model";
defineProps<{ items: ProjectSummary[]; active: string; query: string }>();
defineEmits<{
  "update:query": [value: string];
  open: [item: ProjectSummary];
  remove: [item: ProjectSummary];
  create: [];
  refresh: [];
}>();
</script>
<template>
  <aside class="project-sidebar">
    <div class="library-heading">
      <strong>我的工程</strong
      ><button title="刷新工程" @click="$emit('refresh')">↻</button
      ><button title="新建工程" @click="$emit('create')">＋</button>
    </div>
    <input
      :value="query"
      @input="$emit('update:query', ($event.target as HTMLInputElement).value)"
      placeholder="查找以前的工程…"
      aria-label="搜索工程"
    />
    <div class="project-list">
      <div v-if="!items.length" class="empty">
        工程会自动保存到这里<br />下次打开继续画
      </div>
      <article
        v-for="item in items"
        :key="item.id"
        :class="{ active: item.id === active }"
      >
        <button class="open-project" @click="$emit('open', item)">
          <strong>{{ item.title }}</strong
          ><small>{{
            new Date(item.updatedAt).toLocaleString("zh-CN", {
              month: "short",
              day: "numeric",
              hour: "2-digit",
              minute: "2-digit",
            })
          }}</small></button
        ><button
          class="delete"
          :aria-label="'删除工程 ' + item.title"
          @click="$emit('remove', item)"
        >
          ×
        </button>
      </article>
    </div>
    <small class="local-note">本地工程库 · 按最近编辑排序</small>
  </aside>
</template>
<style scoped>
.project-sidebar {
  width: 175px;
  flex: none;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--line);
  background: var(--field);
  padding: 12px 10px;
  gap: 10px;
}
.library-heading {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
}
.library-heading strong {
  flex: 1;
}
.library-heading button {
  border: 0;
  background: transparent;
  color: var(--muted);
  font-size: 18px;
  cursor: pointer;
}
.project-sidebar input {
  width: 100%;
  min-width: 0;
  box-sizing: border-box;
  padding: 8px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--surface);
  color: inherit;
  font-size: 11px;
}
.project-list {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
.project-list article {
  display: flex;
  align-items: center;
  gap: 4px;
  border-radius: 8px;
  margin-bottom: 5px;
}
.project-list article.active {
  background: var(--selected);
}
.open-project {
  flex: 1;
  min-width: 0;
  border: 0;
  background: transparent;
  color: inherit;
  text-align: left;
  padding: 10px 8px;
  cursor: pointer;
}
.open-project strong {
  font-size: 11px;
  font-weight: 500;
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.open-project small {
  display: block;
  color: var(--muted);
  font-size: 9px;
  margin-top: 5px;
}
.delete {
  background: transparent;
  border: 0;
  color: var(--muted);
  font-size: 15px;
  cursor: pointer;
}
.delete:hover {
  color: #c44653;
}
.empty {
  font-size: 11px;
  line-height: 2;
  color: var(--muted);
  padding: 24px 8px;
}
.local-note {
  font-size: 9px;
  color: var(--muted);
}
@media (max-width: 650px) {
  .project-sidebar {
    width: 135px;
    padding: 8px;
  }
}
</style>
