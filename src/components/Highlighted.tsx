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
  return (
    <>
      {characters.map((character, index) =>
        marked.has(index) ? (
          <mark key={index}>{character}</mark>
        ) : (
          <span key={index}>{character}</span>
        ),
      )}
    </>
  );
}
