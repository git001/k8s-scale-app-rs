# Builds the diagrams and PDFs of the documentation, and raises the base images.
# The results are committed.
#
#   make            diagrams and PDFs, only what changed
#   make diagrams   docs/diagrams/*.dot -> docs/images/*.svg
#   make pdf        docs/manual/*.md    -> docs/pdf/manual.pdf, one PDF of all chapters
#                   docs/design/*.md    -> docs/pdf/*.pdf
#   make clean-docs remove the results
#   make base-images  set the base images in the Containerfiles to the current
#                     versions and digests (needs skopeo)
#
# Needs Graphviz (dot), pandoc, typst and the fonts IBM Plex Sans and Mono, on
# Fedora: dnf install ibm-plex-sans-fonts ibm-plex-mono-fonts

# The shared look of all diagrams. The cairo renderer draws text as paths, so
# the fonts are the same in browsers and in the PDF. The frame is the subgraph
# cluster_frame in every diagram.
DOTFLAGS := -Tsvg:cairo \
	-Gfontname="IBM Plex Sans" -Gnodesep=0.4 -Granksep=0.45 \
	-Nfontname="IBM Plex Sans" -Nfontsize=11 -Nshape=box -Nstyle=rounded,filled -Nfillcolor=white \
	-Efontname="IBM Plex Sans" -Efontsize=10

# A fixed creation date: without it, every build gives a different PDF.
export SOURCE_DATE_EPOCH := 0

PANDOC_FILES := $(wildcard docs/pandoc/*)

SVGS := $(patsubst docs/diagrams/%.dot,docs/images/%.svg,$(wildcard docs/diagrams/*.dot))
CHAPTERS := $(sort $(wildcard docs/manual/[0-9]*.md))
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
PDFS := docs/pdf/manual.pdf $(patsubst docs/design/%.md,docs/pdf/%.pdf,$(wildcard docs/design/*.md))

.PHONY: docs diagrams pdf clean-docs fonts base-images
.DELETE_ON_ERROR:

docs: diagrams pdf
diagrams: $(SVGS)
pdf: $(PDFS)

# Without this check, dot and typst would silently use another font.
fonts:
	@for font in "IBM Plex Sans" "IBM Plex Mono"; do \
		fc-list "$$font" | grep -q . || { echo "ERROR: font $$font is not installed" >&2; exit 1; }; \
	done

docs/images/%.svg: docs/diagrams/%.dot Makefile | fonts
	@mkdir -p $(@D)
	dot $(DOTFLAGS) $< -o $@

# The chapters keep their heading levels, and get numbers and a table of contents.
docs/pdf/manual.pdf: $(CHAPTERS) $(PANDOC_FILES) $(SVGS) Cargo.toml Makefile | fonts
	@mkdir -p $(@D)
	pandoc --defaults=docs/pandoc/defaults.yaml --resource-path=docs/manual \
		--shift-heading-level-by=0 --toc --number-sections \
		--metadata=title:k8s-scale-app-rs --metadata=subtitle:"Manual for version $(VERSION)" \
		--metadata=lang:en $(CHAPTERS) -o $@

docs/pdf/%.pdf: docs/design/%.md $(PANDOC_FILES) $(SVGS) Makefile | fonts
	@mkdir -p $(@D)
	pandoc --defaults=docs/pandoc/defaults.yaml --resource-path=$(<D) $< -o $@

clean-docs:
	rm -f $(SVGS) $(PDFS)

base-images:
	scripts/base-images.sh
