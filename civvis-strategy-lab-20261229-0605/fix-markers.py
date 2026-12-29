from pathlib import Path
def move(f,first,last):
 p=Path(f);s=p.read_text();start=s.index(first);end=s.index('\n',s.index(last,start))+1
 b=s[start:end];s=s[:start]+s[end:]
 ref=s.index('settler-turns-home-at-once') if f.endswith('genes.rs') else s.index('    // ---- append: s-s')
 here=s.rindex('\n',0,s.index('// ---- append: t-z',ref))+1
 assert s.rfind('// ---- append: s-s',0,here)>=0 and 'settler' in s[here-260:here]
 p.write_text(s[:here]+b+s[here:])
move('src/ai/advanced.rs','    /// Time Feudalism and Serfdom to a Science seat', '    science_feudalism_for_builders: bool,')
move('src/ai/advanced/genes.rs','    // In six live Science games Divine Right came before', '    Gene { tag: "science-feudalism-for-builders"')
move('src/ai/advanced/treatment_flags.rs',"        /// Take Feudalism earlier on Science seats", "        science_feudalism_for_builders =>")
