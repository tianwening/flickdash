interface Props {
  text: string;
  positions: number[];
}

export function Highlighted({ text, positions }: Props) {
  if (positions.length === 0) return <>{text}</>;
  const characters = Array.from(text);
  const marked = new Set(
    positions.filter((index) => Number.isInteger(index) && index >= 0 && index < characters.length),
  );
  if (marked.size === 0) return <>{text}</>;
  const items = characters.map((character, offset) => ({
    key: `${offset}:${character}`,
    character,
    isMarked: marked.has(offset),
  }));
  return (
    <>
      {items.map((item) =>
        item.isMarked ? (
          <mark key={item.key}>{item.character}</mark>
        ) : (
          <span key={item.key}>{item.character}</span>
        ),
      )}
    </>
  );
}
