-- Every name a card a list may hold goes by, in the catalog the build serves.
{{ card_names(source('served_catalog', 'items'), source('served_catalog', 'faces')) }}
