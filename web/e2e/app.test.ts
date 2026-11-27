import { expect, test } from '@playwright/test';

test('lists collected articles and reads one as original, translation and summary', async ({ page }) => {
	await page.goto('/');
	await expect(page.getByRole('link', { name: 'Chat about clocks' })).toBeVisible();
	await page.getByRole('link', { name: 'Lighthouse automation' }).click();

	await expect(page).toHaveURL(/\/articles\/\d+$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Lighthouse automation' })).toBeVisible();
	const panel = page.getByRole('tabpanel');
	await expect(panel.getByText('Engineers studied the problem for weeks').first()).toBeVisible();

	// Opening the article starts both generations; the translation draft streams in while it is written,
	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(async () => {
		const text = await panel.innerText();
		expect(text).toContain('Generating...');
		expect(text).toContain('fake');
	}).toPass({ intervals: [50] });
	// stays on screen while yomiyasu polishes it,
	await expect(async () => {
		const text = await panel.innerText();
		expect(text).toContain('Polishing with yomiyasu...');
		expect(text).toContain('fake translation');
		expect(text).not.toContain('(polished)');
	}).toPass({ intervals: [50] });
	// and is replaced by the polished text.
	await expect(panel).toContainText('fake translation (polished)');
	await expect(panel).not.toContainText('Polishing with yomiyasu');

	await page.getByRole('tab', { name: 'Summary' }).click();
	await expect(panel).toContainText('fake summary (polished)');

	// Saved results are shown again after a reload.
	await page.reload();
	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('fake translation (polished)');
});

test('chats with Claude in one session per article', async ({ page }) => {
	await page.goto('/');
	await page.getByRole('link', { name: 'Chat about clocks' }).click();
	await page.getByRole('button', { name: 'Chat' }).click();
	const dialog = page.getByRole('dialog');
	await expect(dialog.getByText(/&& claude$/)).toBeVisible();

	// Plain Enter must not send: it also confirms Japanese IME conversion.
	const box = dialog.getByRole('textbox', { name: 'Message' });
	await box.fill('first question');
	await box.press('Enter');
	await expect(box).toHaveValue('first question\n');
	await expect(dialog.getByText('Ask Claude anything about this article.')).toBeVisible();

	await box.press('Control+Enter');
	await expect(dialog.getByText('new reply to: first question')).toBeVisible();
	await expect(box).toHaveValue('');
	await expect(dialog.getByText(/&& claude --resume [0-9a-f-]{36}$/)).toBeVisible();

	await box.fill('TOOL SLOW second question');
	await dialog.getByRole('button', { name: 'Send' }).click();
	await expect(dialog.getByText('Bash: echo hi')).toBeVisible();
	await expect(dialog.getByText('resumed reply to: TOOL SLOW second question')).toBeVisible();

	await page.reload();
	await page.getByRole('button', { name: 'Chat' }).click();
	await expect(page.getByRole('dialog').getByText('first question', { exact: true })).toBeVisible();
	await expect(page.getByRole('dialog').getByText('resumed reply to: TOOL SLOW second question')).toBeVisible();
});

test('adds an article by URL', async ({ page }) => {
	await page.goto('/');
	await page.getByRole('button', { name: 'Add link' }).click();
	const url = page.getByRole('textbox', { name: 'URL' });

	// The browser rejects text that is not a URL before anything is sent...
	await url.fill('not a url');
	await page.getByRole('button', { name: 'Add', exact: true }).click();
	expect(await url.evaluate((input: HTMLInputElement) => input.validity.valid)).toBe(false);
	// ...and the server's reason is shown for URLs it cannot add.
	await url.fill('ftp://example.com/file');
	await page.getByRole('button', { name: 'Add', exact: true }).click();
	await expect(page.getByRole('dialog').getByRole('alert')).toContainText('unsupported URL scheme');

	await url.fill('http://127.0.0.1:18081/articles/added');
	await page.getByRole('button', { name: 'Add', exact: true }).click();
	await expect(page).toHaveURL(/\/articles\/\d+$/);
	await expect(page.getByRole('heading', { level: 1 })).toContainText('added');
	await expect(page.getByRole('tabpanel').getByText('Engineers studied the problem for weeks').first()).toBeVisible();

	await page.goto('/');
	await expect(page.getByRole('listitem').first()).toContainText('added');
});
