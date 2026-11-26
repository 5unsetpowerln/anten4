<script lang="ts">
	import Article from './Article.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();
</script>

<!-- A fresh component per article, so polling and streams of the previous one are torn down. -->
{#key params.id}
	<Article id={Number(params.id)} />
{/key}
