// A long table goes on over the next page instead of running off this one.
#show figure.where(kind: table): set block(breakable: true)
#show table.cell: set align(left)
#show table: set par(justify: false)
// The longest code lines fit on the page.
#show raw.where(block: true): set text(size: 0.83em)
// A tall diagram leaves room for its caption.
#show figure.where(kind: image): it => layout(size => {
  let height = measure(it, width: size.width).height
  let limit = 23cm
  if height > limit { align(center, scale(limit / height * 100%, reflow: true, it)) } else { it }
})
