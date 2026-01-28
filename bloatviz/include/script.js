"use strict";

var details_type, details_name, details_size, searchbtn, unzoombtn, matchedtxt, svg, searching, frames, known_font_width;
function init(evt) {
    details_type = document.getElementById("details-type").firstChild;
    details_name = document.getElementById("details-name").firstChild;
    details_size = document.getElementById("details-size").firstChild;
    searchbtn = document.getElementById("search");
    unzoombtn = document.getElementById("unzoom");
    matchedtxt = document.getElementById("matched");
    svg = document.getElementsByTagName("svg")[0];
    frames = document.getElementById("frames");
    // known_font_width = get_monospace_width(frames);
    searching = 0;

    searchbtn.classList.remove("hide");

    // Use GET parameters to restore a visualization's state.
    var params = get_params();
    if (params.x && params.y)
        zoom(find_group(document.querySelector('[*|x-sv-x="' + params.x + '"][x-sv-y="' + params.y + '"]')));
    if (params.s)
        search(params.s);
}
// event listeners
window.addEventListener("click", function(e) {
    var target = find_group(e.target);
    if (target) {
        if (target.nodeName == "a") {
            if (e.ctrlKey === false) return;
            e.preventDefault();
        }
        if (target.classList.contains("parent")) {
            var parent_id = target.attributes["x-parent-id"];
            if (parent_id == undefined) {
                unzoom();
            } else {
                var el = document.getElementById(parent_id.value);
                if (el === null) {
                    unzoom();
                } else {
                    zoom(el);
                }
            }
        } else {
            zoom(target);
        }

        // set parameters for zoom state
        var el = target.querySelector("rect");
        if (el && el.attributes && el.attributes.y && el.attributes["x-sv-x"] && el.attributes["x-sv-y"]) {
            var params = get_params()
            params.x = el.attributes["x-sv-x"].value;
            params.y = el.attributes["x-sv-y"].value;
            history.replaceState(null, null, parse_params(params));
        }
    }
    else if (e.target.id == "unzoom") {
        unzoom();

        // remove zoom state
        var params = get_params();
        if (params.x) delete params.x;
        if (params.y) delete params.y;
        history.replaceState(null, null, parse_params(params));
    }
    else if (e.target.id == "search") search_prompt();
}, false)
// mouse-over for info
// show
window.addEventListener("mouseover", function(e) {
    var target = find_group(e.target);
    if (target) {
        details_type.nodeValue = g_to_nametype(target);
        details_name.nodeValue = g_to_text(target);
        details_size.nodeValue = g_to_size(target);
    }
}, false)
// clear
window.addEventListener("mouseout", function(e) {
    var target = find_group(e.target);
    if (target) {
        details_type.nodeValue = ' ';
        details_name.nodeValue = ' ';
        details_size.nodeValue = ' ';
    }
}, false)
// ctrl-F for search
window.addEventListener("keydown",function (e) {
    if (e.keyCode === 114 || (e.ctrlKey && e.keyCode === 70)) {
        e.preventDefault();
        search_prompt();
    }
}, false)
// functions
function get_params() {
    var params = {};
    var paramsarr = window.location.search.substr(1).split('&');
    for (var i = 0; i < paramsarr.length; ++i) {
        var tmp = paramsarr[i].split("=");
        if (!tmp[0] || !tmp[1]) continue;
        params[tmp[0]]  = decodeURIComponent(tmp[1]);
    }
    return params;
}
function parse_params(params) {
    var uri = "?";
    for (var key in params) {
        uri += key + '=' + encodeURIComponent(params[key]) + '&';
    }
    if (uri.slice(-1) == "&")
        uri = uri.substring(0, uri.length - 1);
    if (uri == '?')
        uri = window.location.href.split('?')[0];
    return uri;
}
function find_child(node, selector) {
    var children = node.querySelectorAll(selector);
    if (children.length) return children[0];
    return;
}
function find_group(node) {
    if (!node) {
        return;
    }
    var parent = node.parentElement;
    if (!parent) return;
    if (parent.id == "frames") return node;
    return find_group(parent);
}
function orig_save(e, attr, val) {
    if (e.attributes["x-sv-orig_" + attr] != undefined) return;
    if (e.attributes[attr] == undefined) return;
    if (val == undefined) val = e.attributes[attr].value;
    e.setAttribute("x-sv-orig_" + attr, val);
}
function orig_load(e, attr) {
    if (e.attributes["x-sv-orig_"+attr] == undefined) return;
    e.attributes[attr].value = e.attributes["x-sv-orig_" + attr].value;
    e.removeAttribute("x-sv-orig_" + attr);
}
function g_to_text(e) {
    var text = find_child(e, "title").firstChild.nodeValue;
    return (text)
}
function g_to_nametype(e) {
    var text = e.attributes["x-nametype"].value;
    return (text)
}
function g_to_size(e) {
    var of = e.attributes["x-sv-own-file"].value;
    var ov = e.attributes["x-sv-own-vm"].value;
    var cf = e.attributes["x-sv-child-file"].value;
    var cv = e.attributes["x-sv-child-vm"].value;
    return "Filesize: " + of + "\tVmsize: " + ov + "\t\t\tChild filesize: " + cf + "\tChild vmsize: " + cv
}
function g_to_func(e) {
    var func = g_to_text(e);
    return (func.trim());
}
// zoom
function zoom_reset(e) {
    if (e.tagName == "rect") {
        e.attributes.x.value = e.attributes["x-sv-x"].value;
        e.attributes.y.value = e.attributes["x-sv-y"].value;
        e.attributes.width.value = e.attributes["x-sv-w"].value;
        e.attributes.height.value = e.attributes["x-sv-h"].value;
    }
    if (e.childNodes == undefined) return;
    for(var i = 0, c = e.childNodes; i < c.length; i++) {
        zoom_reset(c[i]);
    }
}
function zoom_child(e, x, y, zoomed_width_samples, zoomed_height_samples) {
    if (e.tagName == "text") {
        var parent_x = parseFloat(find_child(e.parentNode, "rect[x]").attributes.x.value);
        e.attributes.x.value = format_percent(parent_x + (100 * 3 / frames.attributes.width.value));
        var parent_y = parseFloat(find_child(e.parentNode, "rect[y]").attributes.y.value);
        e.attributes.y.value = format_percent(parent_y + (100 * 3 / frames.attributes.height.value));
    } else if (e.tagName == "rect") {
        e.attributes.x.value = format_percent(100 * (parseFloat(e.attributes["x-sv-x"].value) - x) / zoomed_width_samples);
        e.attributes.width.value = format_percent(100 * parseFloat(e.attributes["x-sv-w"].value) / zoomed_width_samples);
        e.attributes.y.value = format_percent(100 * (parseFloat(e.attributes["x-sv-y"].value) - y) / zoomed_height_samples);
        e.attributes.height.value = format_percent(100 * parseFloat(e.attributes["x-sv-h"].value) / zoomed_height_samples);
    }
    if (e.childNodes == undefined) return;
    for(var i = 0, c = e.childNodes; i < c.length; i++) {
        zoom_child(c[i], x, y, zoomed_width_samples, zoomed_height_samples);
    }
}
function zoom_parent(e) {
    if (e.attributes) {
        if (e.attributes.x != undefined) {
            e.attributes.x.value = "0.0%";
        }
        if (e.attributes.y != undefined) {
            e.attributes.y.value = "0.0%";
        }
        if (e.attributes.width != undefined) {
            e.attributes.width.value = "100.0%";
        }
        if (e.attributes.height != undefined) {
            e.attributes.height.value = "100.0%";
        }
    }
    if (e.childNodes == undefined) return;
    for(var i = 0, c = e.childNodes; i < c.length; i++) {
        zoom_parent(c[i]);
    }
}
function zoom(node) {
    var attr = find_child(node, "rect").attributes;
    var width = parseFloat(attr["x-sv-w"].value);
    var height = parseFloat(attr["x-sv-h"].value);
    var xmin = parseFloat(attr["x-sv-x"].value);
    var ymin = parseFloat(attr["x-sv-y"].value);
    var xmax = xmin + width;
    var ymax = ymin + height;
    unzoombtn.classList.remove("hide");
    var el = frames.children;
    var to_update_text = [];
    for (var i = 0; i < el.length; i++) {
        var e = el[i];
        var a = find_child(e, "rect").attributes;
        var ex = parseFloat(a["x-sv-x"].value);
        var ew = parseFloat(a["x-sv-w"].value);
        var ey = parseFloat(a["x-sv-y"].value);
        var eh = parseFloat(a["x-sv-h"].value);

        if (ex == xmin && ey == ymin && ew == width && eh == height) {
            // Self
            e.classList.remove("hide");
            e.classList.add("parent");
            zoom_parent(e);
            to_update_text.push(e);
        } else if (ex > xmin && ex < xmax && ew < width && ey > ymin && ey < ymax && eh < height) {
            // Child
            e.classList.remove("hide");
            e.classList.remove("parent");
            zoom_child(e, xmin, ymin, width, height);
            to_update_text.push(e);
        } else {
            // Not
            e.classList.add("hide");
            e.classList.remove("parent");
        }
    }
}
function unzoom() {
    unzoombtn.classList.add("hide");
    var el = frames.children;
    for(var i = 0; i < el.length; i++) {
        el[i].classList.remove("parent");
        el[i].classList.remove("hide");
        zoom_reset(el[i]);
    }
}
// search
function reset_search() {
    var el = document.querySelectorAll("#frames rect");
    for (var i = 0; i < el.length; i++) {
        orig_load(el[i], "fill")
    }
    var params = get_params();
    delete params.s;
    history.replaceState(null, null, parse_params(params));
}
function search_prompt() {
    if (!searching) {
        var term = prompt("Enter a search term (regexp " +
            "allowed, eg: ^ext4_)", "");
        if (term != null) {
            search(term)
        }
    } else {
        reset_search();
        searching = 0;
        searchbtn.classList.remove("show");
        searchbtn.firstChild.nodeValue = "Search"
        matchedtxt.classList.add("hide");
        matchedtxt.firstChild.nodeValue = ""
    }
}
function search(term) {
    var re = new RegExp(term, "i");
    var el = frames.children;
    var matches = new Object();
    var maxwidth = 0;
    var maxheight = 0;
    for (var i = 0; i < el.length; i++) {
        var e = el[i];
        var func = g_to_func(e);
        var rect = find_child(e, "rect");
        if (func == null || rect == null)
            continue;
        // Save max width. Only works as we have a root frame
        // console.log(rect.attributes);
        var w = parseFloat(rect.attributes["x-sv-w"].value);
        if (w > maxwidth)
            maxwidth = w;
        var h = parseFloat(rect.attributes["x-sv-h"].value);
            if (h > maxheight)
                maxheight = h;
        if (!func.match(re)) {
            // highlight
            var x = parseFloat(rect.attributes["x-sv-x"].value);
            var y = parseFloat(rect.attributes["x-sv-y"].value);
            orig_save(rect, "fill");
            rect.attributes.fill.value = "color-mix(in hsl, rgb(0,0,0) 60%, " + rect.attributes["fill"].value + ")";
            // remember matches
            if (matches[(x,y)] == undefined) {
                matches[(x,y)] = w;
            } else {
                if (w > matches[(x,y)]) {
                    // overwrite with parent
                    matches[(x,y)] = w;
                }
            }
            searching = 1;
        }
    }
    if (!searching)
        return;
    var params = get_params();
    params.s = term;
    history.replaceState(null, null, parse_params(params));

    searchbtn.classList.add("show");
    searchbtn.firstChild.nodeValue = "Reset Search";
}
function format_percent(n) {
    return n.toFixed(4) + "%";
}
