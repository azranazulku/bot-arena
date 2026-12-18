import { MAX_BOT_SIZE, readBotFile } from './bot-file';

describe('readBotFile', () => {
  it('returns the checked program under the name of the file', async () => {
    const check = vi.fn().mockResolvedValue(null);
    const bot = await readBotFile(new File([new Uint8Array([1, 2])], 'my-bot.elf'), check);
    expect(bot.name).toBe('my-bot');
    expect([...(await bot.load())]).toEqual([1, 2]);
    expect(check).toHaveBeenCalledOnce();
  });

  it('rejects a large file without reading it', async () => {
    const check = vi.fn();
    const file = new File([new Uint8Array(MAX_BOT_SIZE + 1)], 'large.elf');
    const read = vi.spyOn(file, 'arrayBuffer');
    await expect(readBotFile(file, check)).rejects.toThrow('larger than 256 KiB');
    expect(read).not.toHaveBeenCalled();
    expect(check).not.toHaveBeenCalled();
  });

  it('accepts a file of exactly the largest size', async () => {
    const file = new File([new Uint8Array(MAX_BOT_SIZE)], 'full.elf');
    await expect(readBotFile(file, async () => null)).resolves.toBeDefined();
  });

  it('rejects what the ELF loader rejects', async () => {
    const check = async () => 'not an ELF file';
    await expect(readBotFile(new File(['text'], 'a.txt'), check)).rejects.toThrow(
      'not an ELF file',
    );
  });
});
