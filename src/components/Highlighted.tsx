interface Props {
  text: string;
  positions: number[];
}

export function Highlighted({ text, positions }: Props) {
  if (positions.length === 0) return <>{text}</>;
  const marked = new Set(positions);
  const characters = Array.from(text);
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
