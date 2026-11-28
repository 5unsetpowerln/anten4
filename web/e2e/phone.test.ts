import { expect, test, type Page } from '@playwright/test';

async function expectNoHorizontalScroll(page: Page) {
	const { scrollWidth, clientWidth } = await page.evaluate(() => ({
		scrollWidth: document.documentElement.scrollWidth,
		clientWidth: document.documentElement.clientWidth
	}));
	expect(scrollWidth).toBeLessThanOrEqual(clientWidth);
}

test('fits a 360 px wide screen', async ({ page }) => {
	await page.goto('/');
	await expect(page.getByRole('link', { name: 'Narrow screens' })).toBeVisible();
	await expectNoHorizontalScroll(page);

	// The article has a long unbroken word and a wide code block.
	await page.getByRole('link', { name: 'Narrow screens' }).click();
	await expect(page.getByRole('tabpanel').getByText('Engineers studied the problem for weeks').first()).toBeVisible();
	await expectNoHorizontalScroll(page);

	await page.getByRole('tab', { name: 'Japanese' }).click();
	await expect(page.getByRole('tabpanel')).toContainText('fake translation (polished)');
	await expectNoHorizontalScroll(page);

	// The chat opens at the bottom of the screen, and the article can still be read to its end above it.
	await page.getByRole('button', { name: 'Chat' }).click();
	const chat = page.getByRole('region', { name: 'Chat' });
	await expect(chat.getByRole('textbox', { name: 'Message' })).toBeInViewport();
	const chatBox = (await chat.boundingBox())!;
	expect(chatBox.x).toBe(0);
	expect(chatBox.width).toBe(360);
	expect(chatBox.y + chatBox.height).toBe(740);
	await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
	const article = page.getByRole('article');
	await expect.poll(async () => {
		const box = (await article.boundingBox())!;
		return box.y + box.height;
	}).toBeLessThanOrEqual(chatBox.y);
	await expectNoHorizontalScroll(page);

	// Dragging the bar above it 100 px up makes it 100 px taller.
	const separator = page.getByRole('separator', { name: 'Resize chat' });
	const handle = (await separator.boundingBox())!;
	const x = handle.x + handle.width / 2;
	await page.mouse.move(x, handle.y + handle.height / 2);
	await page.mouse.down();
	await page.mouse.move(x, handle.y + handle.height / 2 - 100, { steps: 5 });
	await page.mouse.up();
	expect((await chat.boundingBox())!.height).toBe(chatBox.height + 100);

	// The command to continue in a terminal is folded away until it is asked for.
	const terminal = chat.getByRole('button', { name: 'Continue this session in a terminal on the server' });
	const command = chat.getByText(/&& claude$/);
	await expect(terminal).toHaveAttribute('aria-expanded', 'false');
	await expect(command).toBeHidden();
	await expect(chat.getByRole('button', { name: 'Copy' })).toBeHidden();
	await terminal.click();
	await expect(command).toBeVisible();
	await expect(chat.getByRole('button', { name: 'Copy' })).toBeVisible();
	await expectNoHorizontalScroll(page);
	await terminal.click();
	await expect(command).toBeHidden();

	// The offline page's form and sources wrap within the width.
	await page.goto('/offline');
	await expect(page.getByRole('group', { name: 'Sources' }).getByRole('checkbox')).toHaveCount(6);
	await expectNoHorizontalScroll(page);

	// The usage tables scroll inside their own box.
	await page.goto('/usage');
	await expect(page.getByRole('heading', { level: 1, name: 'Usage' })).toBeVisible();
	await expect(page.getByRole('table', { name: 'By use' })).toBeVisible();
	await expectNoHorizontalScroll(page);
});
