<script lang="ts">
  import { commands } from "@nomoji/ipc";
  import { describeApp } from "./app-info";
</script>

<main>
  {#await describeApp(commands.appInfo) then description}
    <p role="status">{description}</p>
  {/await}
</main>
