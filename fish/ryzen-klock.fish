# One command per power mode; see `ryzen-klock --help`.
function low --description 'Power mode: firmware low-power profile'
    sudo ryzen-klock low
end

function balanced --description 'Power mode: everyday limits'
    sudo ryzen-klock balanced
end

function performance --description 'Power mode: 54 W bursts, then the best sustained limits'
    sudo ryzen-klock performance
end

function bench --description 'Power mode: everything at maximum, for tests only'
    sudo ryzen-klock bench
end
