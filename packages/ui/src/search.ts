/** Match every word independently so a query can mix names, authors and other labels. */
export function matchWords(query: string) {
  const terms = query.trim().toLowerCase().split(/\s+/);
  return (value: string) => {
    const text = value.toLowerCase();
    return terms.every((word) => text.includes(word));
  };
}
