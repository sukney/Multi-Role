<template>
  <FileManager :api="fileApi" :current-user-id="getUser()?.id" />
</template>

<script setup lang="ts">
import FileManager from '@shared/components/FileManager.vue'
import { fileApi } from '../../../api'
import { getUser } from '../../../store/auth'
</script>
